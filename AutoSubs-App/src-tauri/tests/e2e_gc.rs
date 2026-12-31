//! Layer 4 E2E tests: RAM/VRAM `ModelCache` drop-before-allocate lifecycle,
//! concurrent `force_free_memory()` safety, `MemoryWatchdog` idle eviction
//! policies (`"immediate"`, `"2m"`, `"5m"`, `"never"`), and `StorageGC`
//! staleness precision (never deleting active `.part` files, real models, or
//! `models-config.json`).

use dubs_lib::memory_gc::{
    clean_temp_storage_dirs, force_free_memory, scan_temp_storage_dirs,
    spawn_memory_watchdog_with_interval, IdleEvictTimeout, ModelCache,
};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use tauri::Manager;

struct TrackedModel {
    name: &'static str,
    live: Arc<AtomicUsize>,
    peak: Arc<AtomicUsize>,
    events: Arc<Mutex<Vec<String>>>,
}

impl TrackedModel {
    fn new(
        name: &'static str,
        live: Arc<AtomicUsize>,
        peak: Arc<AtomicUsize>,
        events: Arc<Mutex<Vec<String>>>,
    ) -> Self {
        let now_live = live.fetch_add(1, Ordering::SeqCst) + 1;
        peak.fetch_max(now_live, Ordering::SeqCst);
        events.lock().unwrap().push(format!("alloc:{name}"));
        Self {
            name,
            live,
            peak,
            events,
        }
    }
}

impl Drop for TrackedModel {
    fn drop(&mut self) {
        self.live.fetch_sub(1, Ordering::SeqCst);
        let _ = &self.peak;
        self.events.lock().unwrap().push(format!("drop:{}", self.name));
    }
}

#[test]
fn model_cache_drops_model_a_before_allocating_model_b() {
    let cache = ModelCache::new(IdleEvictTimeout::FiveMinutes);
    let live = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let events = Arc::new(Mutex::new(Vec::new()));
    let t0 = Instant::now();

    cache.store_with("model-a".into(), 512 * 1024 * 1024, t0, || {
        Some(Box::new(TrackedModel::new(
            "A",
            live.clone(),
            peak.clone(),
            events.clone(),
        )))
    });
    assert_eq!(live.load(Ordering::SeqCst), 1);
    assert_eq!(cache.snapshot().0.as_deref(), Some("model-a"));

    cache.store_with("model-b".into(), 768 * 1024 * 1024, t0 + Duration::from_secs(1), || {
        Some(Box::new(TrackedModel::new(
            "B",
            live.clone(),
            peak.clone(),
            events.clone(),
        )))
    });
    assert_eq!(live.load(Ordering::SeqCst), 1);
    assert_eq!(
        peak.load(Ordering::SeqCst),
        1,
        "peak live models must never exceed 1 when switching A -> B"
    );
    assert_eq!(cache.snapshot().0.as_deref(), Some("model-b"));

    cache.evict_now();
    assert_eq!(live.load(Ordering::SeqCst), 0);
    assert_eq!(
        *events.lock().unwrap(),
        vec!["alloc:A", "drop:A", "alloc:B", "drop:B"]
    );
}

#[test]
fn force_free_memory_idle_and_concurrent_has_zero_deadlocks_or_panics() {
    let cache = ModelCache::new(IdleEvictTimeout::FiveMinutes);
    let app = tauri::test::mock_app();
    app.manage(cache.clone());

    // 1. Idle call returns None / 0 bytes cleanly.
    let idle_res = force_free_memory(app.state::<ModelCache>());
    assert_eq!(idle_res.evicted_model_id, None);
    assert_eq!(idle_res.freed_bytes_estimate, 0);

    // 2. Active call evicts the warm model and reports its byte estimate.
    cache.store("qwen3-asr-1.7b".into(), 123_456, None, Instant::now());
    let active_res = force_free_memory(app.state::<ModelCache>());
    assert_eq!(active_res.evicted_model_id.as_deref(), Some("qwen3-asr-1.7b"));
    assert_eq!(active_res.freed_bytes_estimate, 123_456);
    assert!(cache.snapshot().0.is_none());

    // 3. Heavy concurrent stress: writers, touchers, snapshotters, and evictors.
    let live = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut handles = Vec::new();

    for i in 0..4 {
        let c = cache.clone();
        let l = live.clone();
        let p = peak.clone();
        let e = events.clone();
        handles.push(thread::spawn(move || {
            for j in 0..50 {
                let id = format!("worker-{i}-model-{j}");
                c.store_with(id, (j as u64 + 1) * 1024, Instant::now(), || {
                    Some(Box::new(TrackedModel::new(
                        "X",
                        l.clone(),
                        p.clone(),
                        e.clone(),
                    )))
                });
            }
        }));
    }

    for _ in 0..2 {
        let c = cache.clone();
        handles.push(thread::spawn(move || {
            for _ in 0..100 {
                let (id, _, _) = c.snapshot();
                if let Some(id) = id {
                    c.touch(&id, Instant::now());
                }
                thread::yield_now();
            }
        }));
    }

    for _ in 0..2 {
        let c = cache.clone();
        handles.push(thread::spawn(move || {
            for _ in 0..100 {
                let _ = c.evict_now();
                let _ = c.evict_if_idle(Instant::now());
                thread::yield_now();
            }
        }));
    }

    for h in handles {
        h.join().expect("worker thread panicked or deadlocked");
    }

    // Final force_free_memory leaves zero live model payloads.
    let _ = force_free_memory(app.state::<ModelCache>());
    assert_eq!(live.load(Ordering::SeqCst), 0);
    assert_eq!(peak.load(Ordering::SeqCst), 1);
    assert!(cache.snapshot().0.is_none());
}

#[test]
fn memory_watchdog_policies_immediate_2m_5m_and_never() {
    // Verify JSON serde wire names match the frontend contract.
    assert_eq!(
        serde_json::from_str::<IdleEvictTimeout>(r#""immediate""#).unwrap(),
        IdleEvictTimeout::Immediate
    );
    assert_eq!(
        serde_json::from_str::<IdleEvictTimeout>(r#""2m""#).unwrap(),
        IdleEvictTimeout::TwoMinutes
    );
    assert_eq!(
        serde_json::from_str::<IdleEvictTimeout>(r#""5m""#).unwrap(),
        IdleEvictTimeout::FiveMinutes
    );
    assert_eq!(
        serde_json::from_str::<IdleEvictTimeout>(r#""never""#).unwrap(),
        IdleEvictTimeout::Never
    );

    let t0 = Instant::now();

    // Immediate: evicts at elapsed 0.
    let imm = ModelCache::new(IdleEvictTimeout::Immediate);
    imm.store("m-imm".into(), 100, None, t0);
    assert_eq!(imm.evict_if_idle(t0), Some(("m-imm".into(), 100)));

    // 2m: stays at 119s, touch resets timer, evicts at +120s from last touch.
    let c2 = ModelCache::new(IdleEvictTimeout::TwoMinutes);
    c2.store("m-2m".into(), 200, None, t0);
    assert!(c2.evict_if_idle(t0 + Duration::from_secs(119)).is_none());
    c2.touch("m-2m", t0 + Duration::from_secs(90));
    assert!(c2.evict_if_idle(t0 + Duration::from_secs(209)).is_none());
    assert_eq!(
        c2.evict_if_idle(t0 + Duration::from_secs(210)),
        Some(("m-2m".into(), 200))
    );

    // 5m: stays at 299s, evicts at 300s.
    let c5 = ModelCache::new(IdleEvictTimeout::FiveMinutes);
    c5.store("m-5m".into(), 300, None, t0);
    assert!(c5.evict_if_idle(t0 + Duration::from_secs(299)).is_none());
    assert_eq!(
        c5.evict_if_idle(t0 + Duration::from_secs(300)),
        Some(("m-5m".into(), 300))
    );

    // Never: survives arbitrarily long idle window.
    let cn = ModelCache::new(IdleEvictTimeout::Never);
    cn.store("m-never".into(), 400, None, t0);
    assert!(cn.evict_if_idle(t0 + Duration::from_secs(10 * 86_400)).is_none());
    assert_eq!(cn.snapshot().0.as_deref(), Some("m-never"));
}

#[tokio::test]
async fn memory_watchdog_async_task_evicts_immediate_model() {
    let cache = ModelCache::new(IdleEvictTimeout::Immediate);
    cache.store("tinyasr:en-es-it-pt".into(), 42_000, None, Instant::now());

    let handle = spawn_memory_watchdog_with_interval(cache.clone(), Duration::from_millis(15));
    tokio::time::sleep(Duration::from_millis(80)).await;
    handle.abort();

    assert!(
        cache.snapshot().0.is_none(),
        "async MemoryWatchdog must evict immediate-timeout model"
    );
}

fn write_with_age(path: &std::path::Path, bytes: &[u8], age: Duration) {
    let file = fs::File::create(path).unwrap();
    use std::io::Write;
    let mut f = file;
    f.write_all(bytes).unwrap();
    let mtime = SystemTime::now() - age;
    f.set_modified(mtime).unwrap();
}

#[test]
fn storage_gc_deletes_only_stale_temp_artifacts_and_protects_active_and_real_models() {
    let tmp = tempfile::tempdir().unwrap();
    let models_dir = tmp.path().join("models");
    let cache_dir = tmp.path().join("cache");
    let previews_dir = tmp.path().join("caption-previews");
    let log_dir = tmp.path().join("logs");
    for d in [&models_dir, &cache_dir, &previews_dir, &log_dir] {
        fs::create_dir_all(d).unwrap();
    }

    // MUST DELETE:
    let stale_part = models_dir.join("abandoned.gguf.part");
    let temp_wav = cache_dir.join("timeline-export.wav");
    let temp_pcm = cache_dir.join("timeline-export.pcm");
    let old_preview = previews_dir.join("old-style.png");
    let old_log = log_dir.join("dubs.2026-01-01.log");

    write_with_age(&stale_part, &vec![1u8; 100], Duration::from_secs(25 * 3600));
    write_with_age(&temp_wav, &vec![2u8; 200], Duration::from_secs(60));
    write_with_age(&temp_pcm, &vec![3u8; 150], Duration::from_secs(60));
    write_with_age(&old_preview, &vec![4u8; 50], Duration::from_secs(8 * 86_400));
    write_with_age(&old_log, &vec![5u8; 25], Duration::from_secs(8 * 86_400));

    // MUST NEVER DELETE:
    let active_part = models_dir.join("active-download.gguf.part");
    let real_gguf = models_dir.join("parakeet-unified-en-0.6b.gguf");
    let real_tzf = models_dir.join("en-es-it-pt.tzf.gz");
    let models_config = models_dir.join("models-config.json");
    let fresh_preview = previews_dir.join("current-style.png");
    let fresh_log = log_dir.join("dubs.today.log");

    write_with_age(&active_part, &vec![9u8; 500], Duration::from_secs(120));
    write_with_age(&real_gguf, &vec![8u8; 1024], Duration::from_secs(30 * 86_400));
    write_with_age(&real_tzf, &vec![7u8; 1024], Duration::from_secs(30 * 86_400));
    write_with_age(&models_config, br#"{"modelsDir":"/mnt/models"}"#, Duration::from_secs(30 * 86_400));
    write_with_age(&fresh_preview, &vec![6u8; 80], Duration::from_secs(3600));
    write_with_age(&fresh_log, &vec![6u8; 40], Duration::from_secs(3600));

    let now = SystemTime::now();

    let report = scan_temp_storage_dirs(
        Some(&models_dir),
        Some(&cache_dir),
        Some(&previews_dir),
        Some(&log_dir),
        now,
    );
    assert_eq!(report.part_files, 1, "only stale .part (>24h) should match");
    assert_eq!(report.temp_audio_files, 2, "both .wav and .pcm should match");
    assert_eq!(report.stale_previews, 1, "only old preview (>7d) should match");
    assert_eq!(report.stale_logs, 1, "only old log (>7d) should match");
    assert_eq!(report.total_files, 5);
    assert_eq!(report.reclaimable_bytes, 100 + 200 + 150 + 50 + 25);

    let cleaned = clean_temp_storage_dirs(
        Some(&models_dir),
        Some(&cache_dir),
        Some(&previews_dir),
        Some(&log_dir),
        now,
    );
    assert_eq!(cleaned.total_files, 5);

    // Confirm deleted:
    assert!(!stale_part.exists(), "stale .part must be deleted");
    assert!(!temp_wav.exists(), "temp .wav must be deleted");
    assert!(!temp_pcm.exists(), "temp .pcm must be deleted");
    assert!(!old_preview.exists(), "old preview must be deleted");
    assert!(!old_log.exists(), "old log must be deleted");

    // Confirm preserved:
    assert!(active_part.exists(), "ACTIVE .part (<5 min) MUST NOT be deleted");
    assert!(real_gguf.exists(), "real .gguf model MUST NEVER be deleted");
    assert!(real_tzf.exists(), "real .tzf.gz model MUST NEVER be deleted");
    assert!(models_config.exists(), "models-config.json MUST NEVER be deleted");
    assert!(fresh_preview.exists(), "fresh preview (<7d) MUST NOT be deleted");
    assert!(fresh_log.exists(), "fresh log (<7d) MUST NOT be deleted");
}
