//! RAM/VRAM lifecycle management (`ModelCache` + `MemoryWatchdog`) and
//! automated disk cleanup (`StorageGC`).
//!
//! Keeps peak memory lean by:
//! - Explicitly dropping cached model payloads (freeing `tinyasr::Models` or
//!   `transcribe_cpp::Model` Vulkan/CUDA/CPU contexts) on switch, Resolve
//!   disconnect, idle timeout, or manual "Free RAM/VRAM" click.
//! - Sweeping stale `.part` downloads (>24h), temp WAV/PCM files in
//!   `app_cache_dir()`, orphaned caption previews (>7d), and logs (>7d).

use serde::{Deserialize, Serialize};
use std::any::Any;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Manager, Runtime};

const STALE_PART_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const STALE_PREVIEW_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const STALE_LOG_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const WATCHDOG_TICK: Duration = Duration::from_secs(30);

/// User-configurable idle eviction policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum IdleEvictTimeout {
    Immediate,
    #[serde(rename = "2m")]
    TwoMinutes,
    #[default]
    #[serde(rename = "5m")]
    FiveMinutes,
    Never,
}

impl IdleEvictTimeout {
    pub fn as_duration(self) -> Option<Duration> {
        match self {
            Self::Immediate => Some(Duration::ZERO),
            Self::TwoMinutes => Some(Duration::from_secs(120)),
            Self::FiveMinutes => Some(Duration::from_secs(300)),
            Self::Never => None,
        }
    }
}

struct CachedModelEntry {
    model_id: String,
    loaded_bytes_estimate: u64,
    last_used: Instant,
    /// RAII handle holding the loaded ASR model context (dropped on eviction).
    _payload: Option<Box<dyn Any + Send>>,
}

struct ModelCacheInner {
    entry: Option<CachedModelEntry>,
    idle_timeout: IdleEvictTimeout,
}

/// Thread-safe RAII cache for the currently warm ASR model.
#[derive(Clone)]
pub struct ModelCache {
    inner: Arc<Mutex<ModelCacheInner>>,
}

impl Default for ModelCache {
    fn default() -> Self {
        Self::new(IdleEvictTimeout::default())
    }
}

impl ModelCache {
    pub fn new(idle_timeout: IdleEvictTimeout) -> Self {
        Self {
            inner: Arc::new(Mutex::new(ModelCacheInner {
                entry: None,
                idle_timeout,
            })),
        }
    }

    /// Stores a loaded model, explicitly dropping any previously cached model first.
    pub fn store(
        &self,
        model_id: String,
        loaded_bytes_estimate: u64,
        payload: Option<Box<dyn Any + Send>>,
        now: Instant,
    ) {
        self.store_with(model_id, loaded_bytes_estimate, now, || payload);
    }

    /// Drops any previously cached model BEFORE invoking `build()` so peak
    /// RAM/VRAM never holds Model A and Model B simultaneously.
    pub fn store_with<F>(
        &self,
        model_id: String,
        loaded_bytes_estimate: u64,
        now: Instant,
        build: F,
    ) where
        F: FnOnce() -> Option<Box<dyn Any + Send>>,
    {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        // Drop old entry first so peak RAM/VRAM never holds two models simultaneously.
        let _old = guard.entry.take();
        drop(_old);
        let payload = build();
        guard.entry = Some(CachedModelEntry {
            model_id,
            loaded_bytes_estimate,
            last_used: now,
            _payload: payload,
        });
    }

    /// Refreshes `last_used` if `model_id` is currently cached.
    pub fn touch(&self, model_id: &str, now: Instant) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = guard.entry.as_mut() {
            if entry.model_id == model_id {
                entry.last_used = now;
            }
        }
    }

    /// Updates the idle eviction policy.
    pub fn set_idle_timeout(&self, timeout: IdleEvictTimeout) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.idle_timeout = timeout;
    }

    /// Evicts the cached model if it has been idle past the configured timeout.
    pub fn evict_if_idle(&self, now: Instant) -> Option<(String, u64)> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let max_idle = guard.idle_timeout.as_duration()?;
        let should_evict = guard
            .entry
            .as_ref()
            .is_some_and(|e| now.saturating_duration_since(e.last_used) >= max_idle);
        if should_evict {
            guard
                .entry
                .take()
                .map(|e| (e.model_id, e.loaded_bytes_estimate))
        } else {
            None
        }
    }

    /// Immediately drops the cached model and returns `(model_id, estimated_bytes)`.
    pub fn evict_now(&self) -> Option<(String, u64)> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .entry
            .take()
            .map(|e| (e.model_id, e.loaded_bytes_estimate))
    }

    /// Returns `(loaded_model_id, estimated_bytes, idle_timeout)`.
    pub fn snapshot(&self) -> (Option<String>, u64, IdleEvictTimeout) {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        match &guard.entry {
            Some(e) => (
                Some(e.model_id.clone()),
                e.loaded_bytes_estimate,
                guard.idle_timeout,
            ),
            None => (None, 0, guard.idle_timeout),
        }
    }
}

/// Spawns the background Tokio `MemoryWatchdog` task checking every `tick`.
pub fn spawn_memory_watchdog_with_interval(
    cache: ModelCache,
    tick: Duration,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(tick);
        loop {
            interval.tick().await;
            if let Some((model_id, bytes)) = cache.evict_if_idle(Instant::now()) {
                tracing::info!(
                    "MemoryWatchdog: evicted idle model '{}' (~{} MB)",
                    model_id,
                    bytes / (1024 * 1024)
                );
            }
        }
    })
}

/// Spawns the background Tokio `MemoryWatchdog` task checking every 30s.
pub fn spawn_memory_watchdog(cache: ModelCache) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(WATCHDOG_TICK);
        loop {
            interval.tick().await;
            if let Some((model_id, bytes)) = cache.evict_if_idle(Instant::now()) {
                tracing::info!(
                    "MemoryWatchdog: evicted idle model '{}' (~{} MB)",
                    model_id,
                    bytes / (1024 * 1024)
                );
            }
        }
    });
}

/// Returns current process resident set size (RSS) in bytes.
pub fn read_process_rss_bytes() -> u64 {
    #[cfg(target_os = "linux")]
    {
        if let Ok(statm) = fs::read_to_string("/proc/self/statm") {
            if let Some(rss_pages) = statm.split_whitespace().nth(1) {
                if let Ok(pages) = rss_pages.parse::<u64>() {
                    return pages.saturating_mul(4096);
                }
            }
        }
    }
    0
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryStats {
    pub process_rss_bytes: u64,
    pub loaded_model_id: Option<String>,
    pub loaded_model_bytes_estimate: u64,
    pub idle_timeout: IdleEvictTimeout,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeMemoryResult {
    pub evicted_model_id: Option<String>,
    pub freed_bytes_estimate: u64,
    pub process_rss_bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TempStorageReport {
    pub reclaimable_bytes: u64,
    pub part_files: usize,
    pub temp_audio_files: usize,
    pub stale_previews: usize,
    pub stale_logs: usize,
    pub total_files: usize,
}

fn is_older_than(meta: &fs::Metadata, now: SystemTime, max_age: Duration) -> bool {
    let Ok(modified) = meta.modified() else {
        return false;
    };
    now.duration_since(modified)
        .is_ok_and(|age| age >= max_age)
}

fn collect_stale_files(
    models_dir: Option<&Path>,
    cache_dir: Option<&Path>,
    previews_dir: Option<&Path>,
    log_dir: Option<&Path>,
    now: SystemTime,
) -> (Vec<(PathBuf, u64)>, TempStorageReport) {
    let mut targets: Vec<(PathBuf, u64)> = Vec::new();
    let mut report = TempStorageReport::default();

    // 1. Stale `.part` downloads older than 24h in models_dir.
    if let Some(dir) = models_dir {
        fn walk_parts(
            cur: &Path,
            now: SystemTime,
            targets: &mut Vec<(PathBuf, u64)>,
            report: &mut TempStorageReport,
        ) {
            let Ok(entries) = fs::read_dir(cur) else {
                return;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    walk_parts(&p, now, targets, report);
                } else if p
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("part"))
                {
                    if let Ok(meta) = entry.metadata() {
                        if is_older_than(&meta, now, STALE_PART_AGE) {
                            let len = meta.len();
                            targets.push((p, len));
                            report.part_files += 1;
                            report.reclaimable_bytes = report.reclaimable_bytes.saturating_add(len);
                        }
                    }
                }
            }
        }
        walk_parts(dir, now, &mut targets, &mut report);
    }

    // 2. Temp extracted WAV/PCM files in app_cache_dir().
    if let Some(dir) = cache_dir {
        fn walk_temp_audio(
            cur: &Path,
            targets: &mut Vec<(PathBuf, u64)>,
            report: &mut TempStorageReport,
        ) {
            let Ok(entries) = fs::read_dir(cur) else {
                return;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    walk_temp_audio(&p, targets, report);
                } else if p.extension().is_some_and(|e| {
                    e.eq_ignore_ascii_case("wav") || e.eq_ignore_ascii_case("pcm")
                }) {
                    if let Ok(meta) = entry.metadata() {
                        let len = meta.len();
                        targets.push((p, len));
                        report.temp_audio_files += 1;
                        report.reclaimable_bytes = report.reclaimable_bytes.saturating_add(len);
                    }
                }
            }
        }
        walk_temp_audio(dir, &mut targets, &mut report);
    }

    // 3. Orphaned preview stills older than 7 days.
    if let Some(dir) = previews_dir {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    if let Ok(meta) = entry.metadata() {
                        if is_older_than(&meta, now, STALE_PREVIEW_AGE) {
                            let len = meta.len();
                            targets.push((p, len));
                            report.stale_previews += 1;
                            report.reclaimable_bytes = report.reclaimable_bytes.saturating_add(len);
                        }
                    }
                }
            }
        }
    }

    // 4. Log files older than 7 days.
    if let Some(dir) = log_dir {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    if let Ok(meta) = entry.metadata() {
                        if is_older_than(&meta, now, STALE_LOG_AGE) {
                            let len = meta.len();
                            targets.push((p, len));
                            report.stale_logs += 1;
                            report.reclaimable_bytes = report.reclaimable_bytes.saturating_add(len);
                        }
                    }
                }
            }
        }
    }

    report.total_files = targets.len();
    (targets, report)
}

/// Pure helper scanning temp storage directories without deleting anything.
pub fn scan_temp_storage_dirs(
    models_dir: Option<&Path>,
    cache_dir: Option<&Path>,
    previews_dir: Option<&Path>,
    log_dir: Option<&Path>,
    now: SystemTime,
) -> TempStorageReport {
    collect_stale_files(models_dir, cache_dir, previews_dir, log_dir, now).1
}

/// Pure helper scanning and deleting stale temp files, returning freed stats.
pub fn clean_temp_storage_dirs(
    models_dir: Option<&Path>,
    cache_dir: Option<&Path>,
    previews_dir: Option<&Path>,
    log_dir: Option<&Path>,
    now: SystemTime,
) -> TempStorageReport {
    let (targets, report) =
        collect_stale_files(models_dir, cache_dir, previews_dir, log_dir, now);
    for (path, _) in targets {
        let _ = fs::remove_file(path);
    }
    report
}

fn storage_dirs<R: Runtime>(
    app: &AppHandle<R>,
) -> (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>, Option<PathBuf>) {
    let models_dir = crate::models::get_models_dir(app.clone()).ok();
    let cache_dir = app.path().app_cache_dir().ok();
    let previews_dir = app
        .path()
        .app_local_data_dir()
        .ok()
        .map(|d| d.join("caption-previews"));
    let log_dir = app.path().app_log_dir().ok();
    (models_dir, cache_dir, previews_dir, log_dir)
}

/// Non-blocking startup disk sweep.
pub fn spawn_startup_storage_gc<R: Runtime>(app: AppHandle<R>) {
    tauri::async_runtime::spawn_blocking(move || {
        let (models, cache, previews, logs) = storage_dirs(&app);
        let report = clean_temp_storage_dirs(
            models.as_deref(),
            cache.as_deref(),
            previews.as_deref(),
            logs.as_deref(),
            SystemTime::now(),
        );
        if report.total_files > 0 {
            tracing::info!(
                "StorageGC startup sweep: removed {} stale file(s) ({} bytes)",
                report.total_files,
                report.reclaimable_bytes
            );
        }
    });
}

#[tauri::command]
pub fn get_memory_stats(cache: tauri::State<'_, ModelCache>) -> MemoryStats {
    let (loaded_model_id, loaded_model_bytes_estimate, idle_timeout) = cache.snapshot();
    MemoryStats {
        process_rss_bytes: read_process_rss_bytes(),
        loaded_model_id,
        loaded_model_bytes_estimate,
        idle_timeout,
    }
}

#[tauri::command]
pub fn force_free_memory(cache: tauri::State<'_, ModelCache>) -> FreeMemoryResult {
    let evicted = cache.evict_now();
    let (evicted_model_id, freed_bytes_estimate) = match evicted {
        Some((id, bytes)) => (Some(id), bytes),
        None => (None, 0),
    };
    FreeMemoryResult {
        evicted_model_id,
        freed_bytes_estimate,
        process_rss_bytes: read_process_rss_bytes(),
    }
}

#[tauri::command]
pub fn set_idle_evict_timeout(
    cache: tauri::State<'_, ModelCache>,
    timeout: IdleEvictTimeout,
) -> IdleEvictTimeout {
    cache.set_idle_timeout(timeout);
    timeout
}

#[tauri::command]
pub fn scan_temp_storage<R: Runtime>(app: AppHandle<R>) -> TempStorageReport {
    let (models, cache, previews, logs) = storage_dirs(&app);
    scan_temp_storage_dirs(
        models.as_deref(),
        cache.as_deref(),
        previews.as_deref(),
        logs.as_deref(),
        SystemTime::now(),
    )
}

#[tauri::command]
pub fn clean_temp_storage<R: Runtime>(app: AppHandle<R>) -> TempStorageReport {
    let (models, cache, previews, logs) = storage_dirs(&app);
    clean_temp_storage_dirs(
        models.as_deref(),
        cache.as_deref(),
        previews.as_deref(),
        logs.as_deref(),
        SystemTime::now(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_cache_evicts_after_idle_timeout() {
        let cache = ModelCache::new(IdleEvictTimeout::TwoMinutes);
        let t0 = Instant::now();
        cache.store("tinyasr:en-es-it-pt".into(), 256 * 1024 * 1024, None, t0);

        // Before 2 min: stays cached.
        assert!(cache.evict_if_idle(t0 + Duration::from_secs(60)).is_none());
        assert_eq!(cache.snapshot().0.as_deref(), Some("tinyasr:en-es-it-pt"));

        // At 2 min: evicted.
        let evicted = cache.evict_if_idle(t0 + Duration::from_secs(120));
        assert_eq!(
            evicted,
            Some(("tinyasr:en-es-it-pt".to_string(), 256 * 1024 * 1024))
        );
        assert!(cache.snapshot().0.is_none());
    }

    #[test]
    fn model_cache_never_mode_keeps_model() {
        let cache = ModelCache::new(IdleEvictTimeout::Never);
        let t0 = Instant::now();
        cache.store("parakeet-unified-en-0.6b".into(), 2048 * 1024 * 1024, None, t0);
        assert!(cache.evict_if_idle(t0 + Duration::from_secs(36_000)).is_none());
        assert_eq!(
            cache.snapshot().0.as_deref(),
            Some("parakeet-unified-en-0.6b")
        );
    }

    #[test]
    fn force_evict_clears_model_and_reports_bytes() {
        let cache = ModelCache::new(IdleEvictTimeout::FiveMinutes);
        cache.store("qwen3-asr-1.7b".into(), 5000, None, Instant::now());
        let evicted = cache.evict_now();
        assert_eq!(evicted, Some(("qwen3-asr-1.7b".to_string(), 5000)));
        assert!(cache.evict_now().is_none());
    }

    #[test]
    fn storage_gc_sweeps_stale_part_temp_audio_and_old_logs() {
        let tmp = tempfile::tempdir().unwrap();
        let models_dir = tmp.path().join("models");
        let cache_dir = tmp.path().join("cache");
        let previews_dir = tmp.path().join("previews");
        let log_dir = tmp.path().join("logs");
        for d in [&models_dir, &cache_dir, &previews_dir, &log_dir] {
            fs::create_dir_all(d).unwrap();
        }

        let part_file = models_dir.join("stale.gguf.part");
        let wav_file = cache_dir.join("temp.wav");
        let old_preview = previews_dir.join("old.png");
        let old_log = log_dir.join("dubs.old.log");
        fs::write(&part_file, vec![0u8; 100]).unwrap();
        fs::write(&wav_file, vec![0u8; 200]).unwrap();
        fs::write(&old_preview, vec![0u8; 50]).unwrap();
        fs::write(&old_log, vec![0u8; 25]).unwrap();

        // Advance `now` by 8 days so all stale age checks trigger deterministically.
        let future_now = SystemTime::now() + Duration::from_secs(8 * 24 * 60 * 60);

        let scanned = scan_temp_storage_dirs(
            Some(&models_dir),
            Some(&cache_dir),
            Some(&previews_dir),
            Some(&log_dir),
            future_now,
        );
        assert_eq!(scanned.part_files, 1);
        assert_eq!(scanned.temp_audio_files, 1);
        assert_eq!(scanned.stale_previews, 1);
        assert_eq!(scanned.stale_logs, 1);
        assert_eq!(scanned.reclaimable_bytes, 375);

        let cleaned = clean_temp_storage_dirs(
            Some(&models_dir),
            Some(&cache_dir),
            Some(&previews_dir),
            Some(&log_dir),
            future_now,
        );
        assert_eq!(cleaned.total_files, 4);
        assert!(!part_file.exists());
        assert!(!wav_file.exists());
        assert!(!old_preview.exists());
        assert!(!old_log.exists());
    }
}
