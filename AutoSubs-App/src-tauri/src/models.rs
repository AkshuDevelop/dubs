use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, Runtime};

const MODELS_CONFIG_FILE: &str = "models-config.json";
const BUNDLED_MODELS_SUBDIR: &str = "bundled-models";

/// Model file extensions recognized when scanning a user-chosen directory.
const KNOWN_MODEL_EXTENSIONS: &[&str] = &[
    ".gguf",
    ".tzf.gz",
    ".tzf",
    ".bin.gz",
    ".onnx.gz",
    ".onnx",
];

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModelsConfig {
    models_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelsDirInfo {
    pub path: String,
    pub default_path: String,
    pub is_custom: bool,
    pub free_bytes: u64,
    pub total_models_bytes: u64,
    pub bundled_dir: Option<String>,
    pub bundled_models: Vec<String>,
    pub discovered_models: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetModelsDirResult {
    pub info: ModelsDirInfo,
    pub moved_files: usize,
    pub skipped_files: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelsDirMode {
    Move,
    UseExisting,
    Fresh,
}

fn config_path<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to get app data directory: {e}"))?;
    fs::create_dir_all(&data_dir)
        .map_err(|e| format!("Failed to create app data directory: {e}"))?;
    Ok(data_dir.join(MODELS_CONFIG_FILE))
}

fn load_config<R: Runtime>(app: &AppHandle<R>) -> ModelsConfig {
    let Ok(path) = config_path(app) else {
        return ModelsConfig::default();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return ModelsConfig::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_config<R: Runtime>(app: &AppHandle<R>, cfg: &ModelsConfig) -> Result<(), String> {
    let path = config_path(app)?;
    let tmp = path.with_extension("json.part");
    let data = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize models config: {e}"))?;
    fs::write(&tmp, data).map_err(|e| format!("Failed to write models config: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("Failed to finalize models config: {e}"))?;
    Ok(())
}

/// Pure helper computing the default persistent models directory.
/// Always lives under `app_data_dir/models`, NEVER under `app_cache_dir()`.
pub fn default_models_dir_from(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("models")
}

/// Returns the default persistent models directory (`app_data_dir/models`).
pub fn get_default_models_dir<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|_| "Failed to get app data directory".to_string())?;
    Ok(default_models_dir_from(&data_dir))
}

/// Gets the active persistent models directory.
///
/// Priority:
/// 1. User-chosen `modelsDir` persisted in `models-config.json`, if accessible.
/// 2. Default persistent app data directory: `app_data_dir/models`.
///
/// `app_cache_dir()` is strictly reserved for ephemeral temp audio.
pub fn get_models_dir<R: Runtime>(app: AppHandle<R>) -> Result<PathBuf, String> {
    let default_dir = get_default_models_dir(&app)?;
    let cfg = load_config(&app);

    let model_dir = match cfg.models_dir {
        Some(custom) if !custom.trim().is_empty() => {
            let candidate = PathBuf::from(custom.trim());
            if fs::create_dir_all(&candidate).is_ok() {
                candidate
            } else {
                tracing::warn!(
                    "Custom models directory '{}' is inaccessible; falling back to default '{}'",
                    candidate.display(),
                    default_dir.display()
                );
                default_dir
            }
        }
        _ => default_dir,
    };

    fs::create_dir_all(&model_dir)
        .map_err(|e| format!("Failed to create models directory: {e}"))?;

    Ok(model_dir)
}

/// Returns candidate resource roots across Tauri's `resource_dir()`,
/// package-relative `<exe_dir>/../lib/dubs/resources`, `/usr/lib/dubs/resources`,
/// and `~/.local/lib/dubs/resources` (since `productName` is `"DUBS"` while
/// Linux packages install resources under lowercase `lib/dubs/resources`).
pub fn resource_dir_candidates(tauri_resource_dir: Option<PathBuf>) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = tauri_resource_dir {
        candidates.push(dir.join("resources"));
        candidates.push(dir);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(bin_dir) = exe.parent() {
            if let Some(prefix) = bin_dir.parent() {
                candidates.push(prefix.join("lib").join("dubs").join("resources"));
            }
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        candidates.push(PathBuf::from("/usr/lib/dubs/resources"));
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join(".local").join("lib").join("dubs").join("resources"));
        }
    }
    candidates
}

/// Locates the read-only bundled-models directory inside app resources.
pub fn get_bundled_models_dir<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    let tauri_dir = app.path().resource_dir().ok();
    resource_dir_candidates(tauri_dir)
        .into_iter()
        .map(|base| base.join(BUNDLED_MODELS_SUBDIR))
        .find(|p| p.is_dir())
}

/// Returns available free bytes on the filesystem containing `path` (or its
/// nearest existing ancestor). Uses `statvfs` on Unix.
pub fn get_free_disk_bytes(path: &Path) -> u64 {
    let probe = std::iter::successors(Some(path), |p| p.parent())
        .find(|p| p.exists())
        .unwrap_or(path);

    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        if let Ok(c_path) = CString::new(probe.as_os_str().as_bytes()) {
            let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
            let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) };
            if rc == 0 {
                return (stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64);
            }
        }
    }

    #[cfg(windows)]
    {
        let _ = probe;
    }

    0
}

/// Pre-download/move disk space check requiring `>= 1.25x` `required_bytes`.
pub fn has_enough_disk_space(path: &Path, required_bytes: u64) -> bool {
    let free = get_free_disk_bytes(path);
    if free == 0 {
        // Unable to probe filesystem free space; don't block the user unnecessarily.
        return true;
    }
    let threshold = (required_bytes as f64 * 1.25).ceil() as u64;
    free >= threshold
}

/// Recursively computes total file size inside `dir`.
fn dir_size_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            total = total.saturating_add(dir_size_bytes(&p));
        } else if let Ok(meta) = entry.metadata() {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

fn is_known_model_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    KNOWN_MODEL_EXTENSIONS.iter().any(|ext| lower.ends_with(ext))
}

/// Scans `dir` for recognized model files (`.gguf`, `.tzf.gz`, `.bin.gz`, `.onnx.gz`, etc.).
pub fn scan_model_files(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    fn walk(base: &Path, current: &Path, out: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(current) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else if is_known_model_file(&p) {
                if let Ok(rel) = p.strip_prefix(base) {
                    out.push(rel.to_string_lossy().into_owned());
                }
            }
        }
    }
    walk(dir, dir, &mut found);
    found.sort();
    found
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("read {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Cross-drive safe copy with SHA-256 verification and atomic `.part` rename.
pub fn copy_and_verify_sha256(src: &Path, dst: &Path) -> Result<String, String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("create dir {}: {e}", parent.display()))?;
    }
    let tmp = dst.with_extension("part");
    let src_hash = {
        let mut input = fs::File::open(src).map_err(|e| format!("open src {}: {e}", src.display()))?;
        let mut output = fs::File::create(&tmp).map_err(|e| format!("create tmp {}: {e}", tmp.display()))?;
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = input.read(&mut buf).map_err(|e| format!("read src {}: {e}", src.display()))?;
            if n == 0 {
                break;
            }
            output.write_all(&buf[..n]).map_err(|e| format!("write tmp {}: {e}", tmp.display()))?;
            hasher.update(&buf[..n]);
        }
        output.flush().map_err(|e| format!("flush tmp {}: {e}", tmp.display()))?;
        format!("{:x}", hasher.finalize())
    };

    let dst_hash = sha256_file(&tmp)?;
    if src_hash != dst_hash {
        let _ = fs::remove_file(&tmp);
        return Err(format!(
            "SHA-256 mismatch while moving {} (expected {src_hash}, got {dst_hash})",
            src.display()
        ));
    }

    fs::rename(&tmp, dst).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("rename {} -> {}: {e}", tmp.display(), dst.display())
    })?;
    Ok(src_hash)
}

fn move_dir_contents(src_dir: &Path, dst_dir: &Path) -> Result<(usize, usize), String> {
    let mut moved = 0usize;
    let mut skipped = 0usize;

    fn collect_files(root: &Path, cur: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(cur) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                collect_files(root, &p, out);
            } else if p.is_file() {
                out.push(p);
            }
        }
    }

    let mut files = Vec::new();
    collect_files(src_dir, src_dir, &mut files);

    for src_file in files {
        let rel = src_file
            .strip_prefix(src_dir)
            .map_err(|e| format!("strip prefix: {e}"))?;
        let dst_file = dst_dir.join(rel);
        if dst_file.exists() {
            skipped += 1;
            continue;
        }
        copy_and_verify_sha256(&src_file, &dst_file)?;
        fs::remove_file(&src_file)
            .map_err(|e| format!("remove old {}: {e}", src_file.display()))?;
        moved += 1;
    }

    Ok((moved, skipped))
}

fn build_models_dir_info<R: Runtime>(app: &AppHandle<R>) -> Result<ModelsDirInfo, String> {
    let default_dir = get_default_models_dir(app)?;
    let active_dir = get_models_dir(app.clone())?;
    let bundled_dir = get_bundled_models_dir(app);
    let manager = transcription_engine::ModelManager::new(active_dir.clone())
        .with_bundled_dir(bundled_dir.clone());
    let bundled_models = manager.list_bundled_files();
    let discovered_models = scan_model_files(&active_dir);
    let is_custom = active_dir != default_dir;

    Ok(ModelsDirInfo {
        path: active_dir.to_string_lossy().into_owned(),
        default_path: default_dir.to_string_lossy().into_owned(),
        is_custom,
        free_bytes: get_free_disk_bytes(&active_dir),
        total_models_bytes: dir_size_bytes(&active_dir),
        bundled_dir: bundled_dir.map(|p| p.to_string_lossy().into_owned()),
        bundled_models,
        discovered_models,
    })
}

/// Returns active models directory info, free disk bytes, total models size,
/// and bundled model availability.
#[tauri::command]
pub fn get_models_dir_info<R: Runtime>(app: AppHandle<R>) -> Result<ModelsDirInfo, String> {
    build_models_dir_info(&app)
}

/// Changes the active models directory with `"move"`, `"use_existing"`, or `"fresh"`.
#[tauri::command]
pub async fn set_models_dir<R: Runtime>(
    app: AppHandle<R>,
    new_path: String,
    mode: ModelsDirMode,
) -> Result<SetModelsDirResult, String> {
    let trimmed = new_path.trim();
    if trimmed.is_empty() {
        return Err("Models directory path cannot be empty.".into());
    }
    let target = PathBuf::from(trimmed);
    if !target.is_absolute() {
        return Err("Models directory path must be an absolute path.".into());
    }

    // Refuse placing persistent models inside the ephemeral cache directory.
    if let Ok(cache_dir) = app.path().app_cache_dir() {
        if target.starts_with(&cache_dir) {
            return Err(
                "Models cannot be stored inside the OS cache directory because cleaners may wipe it."
                    .into(),
            );
        }
    }

    fs::create_dir_all(&target)
        .map_err(|e| format!("Failed to create target directory '{}': {e}", target.display()))?;

    let old_dir = get_models_dir(app.clone())?;
    let mut moved_files = 0usize;
    let mut skipped_files = 0usize;

    if matches!(mode, ModelsDirMode::Move) && old_dir != target {
        let required = dir_size_bytes(&old_dir);
        if required > 0 && !has_enough_disk_space(&target, required) {
            return Err(
                "Insufficient free disk space at destination (requires at least 1.25× current models size)."
                    .into(),
            );
        }
        let src = old_dir.clone();
        let dst = target.clone();
        let (m, s) = tauri::async_runtime::spawn_blocking(move || move_dir_contents(&src, &dst))
            .await
            .map_err(|e| format!("Move task failed: {e}"))??;
        moved_files = m;
        skipped_files = s;
    }

    let default_dir = get_default_models_dir(&app)?;
    let cfg = ModelsConfig {
        models_dir: if target == default_dir {
            None
        } else {
            Some(target.to_string_lossy().into_owned())
        },
    };
    save_config(&app, &cfg)?;

    let info = build_models_dir_info(&app)?;
    Ok(SetModelsDirResult {
        info,
        moved_files,
        skipped_files,
    })
}

/// Opens the active persistent models directory in the OS file manager.
#[tauri::command]
pub fn open_models_dir<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    let dir = get_models_dir(app)?;
    #[cfg(target_os = "linux")]
    let cmd = "xdg-open";
    #[cfg(target_os = "windows")]
    let cmd = "explorer";

    std::process::Command::new(cmd)
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("Failed to open models directory '{}': {e}", dir.display()))?;
    Ok(())
}

/// Lists all downloaded models from the active persistent models directory,
/// plus any bundled offline packs marked with a `bundled:` prefix when not
/// overridden in user storage.
#[tauri::command]
pub fn get_downloaded_models<R: Runtime>(app: AppHandle<R>) -> Result<Vec<String>, String> {
    let model_dir = get_models_dir(app.clone())?;
    let mut models = transcription_engine::list_cached_models(&model_dir)
        .map_err(|e| format!("Failed to list cached models: {e}"))?;

    for file in scan_model_files(&model_dir) {
        if !models.contains(&file) {
            models.push(file);
        }
    }

    if let Some(bundled_dir) = get_bundled_models_dir(&app) {
        let manager = transcription_engine::ModelManager::new(model_dir)
            .with_bundled_dir(Some(bundled_dir));
        for name in manager.list_bundled_files() {
            let tag = format!("bundled:{name}");
            if !models.contains(&name) && !models.contains(&tag) {
                models.push(tag);
            }
        }
    }

    Ok(models)
}

/// Deletes a specific model from the user's persistent models directory.
/// Bundled read-only models cannot be deleted from installer resources.
#[tauri::command]
pub fn delete_model<R: Runtime>(model: &str, app: AppHandle<R>) -> Result<(), String> {
    if model.starts_with("bundled:") {
        return Err("Bundled offline models are read-only and cannot be deleted.".into());
    }
    let model_dir = get_models_dir(app)?;

    let deleted = transcription_engine::delete_cached_model(&model_dir, model);
    if deleted {
        return Ok(());
    }
    let direct = model_dir.join(model);
    if direct.is_file() {
        fs::remove_file(&direct).map_err(|e| format!("Failed to delete model '{model}': {e}"))?;
        return Ok(());
    }
    Err(format!(
        "Failed to delete model '{model}' (model may not exist)"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_models_dir_is_never_inside_cache_dir() {
        let fake_data = PathBuf::from("/tmp/dubs-test-data/com.akshudevelop.dubs");
        let fake_cache = PathBuf::from("/tmp/dubs-test-cache/com.akshudevelop.dubs");
        let models = default_models_dir_from(&fake_data);
        assert_eq!(models, fake_data.join("models"));
        assert!(!models.starts_with(&fake_cache));
    }

    #[test]
    fn model_manager_prefers_user_dir_and_falls_back_to_bundled() {
        let tmp = tempfile::tempdir().unwrap();
        let user_dir = tmp.path().join("user");
        let bundled_dir = tmp.path().join("bundled");
        fs::create_dir_all(&user_dir).unwrap();
        fs::create_dir_all(&bundled_dir).unwrap();

        fs::write(bundled_dir.join("en-es-it-pt.tzf.gz"), b"bundled-data").unwrap();
        fs::write(bundled_dir.join("tinylid.bin.gz"), b"bundled-lid").unwrap();
        fs::write(user_dir.join("en-es-it-pt.tzf.gz"), b"user-override").unwrap();

        let mgr = transcription_engine::ModelManager::new(user_dir.clone())
            .with_bundled_dir(Some(bundled_dir.clone()));

        let (p1, is_bundled_1) = mgr.resolve_model_file("en-es-it-pt.tzf.gz").unwrap();
        assert_eq!(p1, user_dir.join("en-es-it-pt.tzf.gz"));
        assert!(!is_bundled_1);

        let (p2, is_bundled_2) = mgr.resolve_model_file("tinylid.bin.gz").unwrap();
        assert_eq!(p2, bundled_dir.join("tinylid.bin.gz"));
        assert!(is_bundled_2);

        assert!(mgr.resolve_model_file("nonexistent.tzf.gz").is_none());
    }

    #[test]
    fn copy_and_verify_sha256_roundtrips_cleanly() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src.tzf.gz");
        let dst = tmp.path().join("nested").join("dst.tzf.gz");
        fs::write(&src, b"hello-tinyasr-weights").unwrap();

        let hash = copy_and_verify_sha256(&src, &dst).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"hello-tinyasr-weights");
        assert_eq!(hash, sha256_file(&dst).unwrap());
    }

    #[test]
    fn disk_space_check_enforces_ratio() {
        let tmp = tempfile::tempdir().unwrap();
        // Requiring 1 byte should always pass on a healthy test filesystem.
        assert!(has_enough_disk_space(tmp.path(), 1));
        // Requiring u64::MAX must always fail.
        assert!(!has_enough_disk_space(tmp.path(), u64::MAX / 2));
    }
}
