//! Layer 3 E2E tests: mock-HTTP model downloads (happy path, SHA-256 mismatch,
//! HTTP 500/404, mid-stream disconnect, user cancel, lock release), custom
//! models directory migration (`set_models_dir` across move/use_existing/fresh),
//! forbidden paths (`app_cache_dir()`, `/tmp`), disk space enforcement (<1.25x),
//! read-only/unmounted target handling, and bundled TinyASR delete protection.

use dubs_lib::models::{
    delete_model_from_dirs, has_enough_disk_space_given, set_models_dir_with_roots,
    validate_models_dir_target, ModelsDirMode,
};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use transcription_engine::model_manager::{
    acquire_download_slot, download_to_with_sha256, is_download_active,
};

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

fn dir_entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn part_files(dir: &Path) -> Vec<String> {
    dir_entries(dir)
        .into_iter()
        .filter(|n| n.ends_with(".part"))
        .collect()
}

/// Creates a temporary test workspace outside `/tmp` so `set_models_dir`
/// accepts valid target directories while still auto-cleaning on drop.
fn persistent_tempdir() -> tempfile::TempDir {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("e2e-storage-tmp");
    fs::create_dir_all(&base).unwrap();
    tempfile::tempdir_in(&base).unwrap()
}

async fn serve_bytes(status_line: &'static str, body: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let mut req = [0u8; 2048];
            let _ = sock.read(&mut req).await;
            let header = format!(
                "HTTP/1.1 {status_line}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = sock.write_all(header.as_bytes()).await;
            let _ = sock.write_all(&body).await;
        }
    });
    format!("http://{addr}/model.gguf")
}

async fn serve_truncated(declared_len: usize, send_bytes: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let mut req = [0u8; 2048];
            let _ = sock.read(&mut req).await;
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {declared_len}\r\nConnection: close\r\n\r\n"
            );
            let _ = sock.write_all(header.as_bytes()).await;
            let _ = sock.write_all(&send_bytes).await;
            let _ = sock.shutdown().await;
        }
    });
    format!("http://{addr}/model.gguf")
}

async fn serve_stalled(declared_len: usize, first_chunk: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let mut req = [0u8; 2048];
            let _ = sock.read(&mut req).await;
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {declared_len}\r\n\r\n"
            );
            let _ = sock.write_all(header.as_bytes()).await;
            let _ = sock.write_all(&first_chunk).await;
            // Hold socket open without sending remaining bytes.
            tokio::time::sleep(Duration::from_secs(10)).await;
        }
    });
    format!("http://{addr}/model.gguf")
}

#[tokio::test]
async fn mock_http_happy_path_verifies_length_sha256_and_renames_atomically() {
    let payload: Vec<u8> = (0..200_000usize).map(|i| (i % 251) as u8).collect();
    let expected_sha = sha256_hex(&payload);
    let url = serve_bytes("200 OK", payload.clone()).await;

    let tmp = persistent_tempdir();
    let dest = tmp.path().join("parakeet.gguf");
    let mut last_progress = (0u64, None);

    let got_sha = download_to_with_sha256(
        &dest,
        &url,
        Some(payload.len() as u64),
        // Pass uppercase hex to verify case-insensitive SHA-256 matching.
        Some(&expected_sha.to_ascii_uppercase()),
        None,
        |done, total| last_progress = (done, total),
    )
    .await
    .expect("happy-path download should succeed");

    assert_eq!(got_sha, expected_sha);
    assert_eq!(last_progress, (200_000, Some(200_000)));
    assert_eq!(fs::read(&dest).unwrap(), payload);
    assert!(part_files(tmp.path()).is_empty(), "no .part file may remain");
    assert_eq!(dir_entries(tmp.path()), vec!["parakeet.gguf"]);
}

#[tokio::test]
async fn mock_http_corrupted_payload_sha256_and_length_mismatch_leave_no_file() {
    let payload: Vec<u8> = vec![0x42; 200_000];
    let tmp = persistent_tempdir();
    let dest = tmp.path().join("corrupt.gguf");

    // 1. SHA-256 mismatch
    let url = serve_bytes("200 OK", payload.clone()).await;
    let err = download_to_with_sha256(
        &dest,
        &url,
        Some(payload.len() as u64),
        Some(&"0".repeat(64)),
        None,
        |_, _| {},
    )
    .await
    .expect_err("SHA-256 mismatch must fail");
    assert!(format!("{err:#}").contains("SHA-256 mismatch"), "{err:#}");
    assert!(!dest.exists(), "corrupt file must never be published");
    assert!(part_files(tmp.path()).is_empty(), ".part must be deleted");

    // 2. Byte length mismatch
    let url2 = serve_bytes("200 OK", payload.clone()).await;
    let err2 = download_to_with_sha256(
        &dest,
        &url2,
        Some(payload.len() as u64 + 17),
        None,
        None,
        |_, _| {},
    )
    .await
    .expect_err("byte-length mismatch must fail");
    assert!(format!("{err2:#}").contains("length mismatch"), "{err2:#}");
    assert!(!dest.exists(), "wrong-length file must never be published");
    assert!(part_files(tmp.path()).is_empty(), ".part must be deleted");
}

#[tokio::test]
async fn mock_http_500_404_disconnect_and_cancel_cleanup_and_release_lock() {
    let tmp = persistent_tempdir();
    let dest = tmp.path().join("model.gguf");

    // A. HTTP 500
    {
        let _guard = acquire_download_slot();
        assert!(is_download_active());
        let url = serve_bytes("500 Internal Server Error", b"boom".to_vec()).await;
        let err = download_to_with_sha256(&dest, &url, None, None, None, |_, _| {})
            .await
            .expect_err("HTTP 500 must fail");
        assert!(format!("{err:#}").contains("500"), "{err:#}");
    }
    assert!(!is_download_active(), "download lock must be released after HTTP 500");
    assert!(!dest.exists());
    assert!(part_files(tmp.path()).is_empty());

    // B. HTTP 404
    {
        let _guard = acquire_download_slot();
        let url = serve_bytes("404 Not Found", b"missing".to_vec()).await;
        let err = download_to_with_sha256(&dest, &url, None, None, None, |_, _| {})
            .await
            .expect_err("HTTP 404 must fail");
        assert!(format!("{err:#}").contains("404"), "{err:#}");
    }
    assert!(!is_download_active(), "download lock must be released after HTTP 404");
    assert!(!dest.exists());
    assert!(part_files(tmp.path()).is_empty());

    // C. Mid-stream disconnect (Content-Length 200_000, closes after 32_768 bytes)
    {
        let _guard = acquire_download_slot();
        let url = serve_truncated(200_000, vec![0xAB; 32_768]).await;
        let err = download_to_with_sha256(&dest, &url, Some(200_000), None, None, |_, _| {})
            .await
            .expect_err("mid-stream disconnect must fail");
        assert!(!format!("{err:#}").is_empty());
    }
    assert!(!is_download_active(), "download lock must be released after disconnect");
    assert!(!dest.exists());
    assert!(part_files(tmp.path()).is_empty());

    // D. User cancel while stalled mid-stream
    {
        let _guard = acquire_download_slot();
        let url = serve_stalled(200_000, vec![0xCD; 16_384]).await;
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_trigger = cancel_flag.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(150)).await;
            cancel_trigger.store(true, Ordering::SeqCst);
        });
        let started = Instant::now();
        let flag_ref = cancel_flag.clone();
        let is_cancelled = move || flag_ref.load(Ordering::SeqCst);
        let err = download_to_with_sha256(&dest, &url, None, None, Some(&is_cancelled), |_, _| {})
            .await
            .expect_err("cancelled download must fail");
        assert!(format!("{err:#}").contains("cancelled"), "{err:#}");
        assert!(started.elapsed() < Duration::from_secs(3), "cancel must abort promptly");
    }
    assert!(!is_download_active(), "download lock must be released after cancel");
    assert!(!dest.exists());
    assert!(part_files(tmp.path()).is_empty());

    // E. Next download succeeds immediately after failures and releases lock
    let good_body = vec![0x77; 150_000];
    let good_sha = sha256_hex(&good_body);
    let url = serve_bytes("200 OK", good_body.clone()).await;
    {
        let _guard = acquire_download_slot();
        let got = download_to_with_sha256(
            &dest,
            &url,
            Some(good_body.len() as u64),
            Some(&good_sha),
            None,
            |_, _| {},
        )
        .await
        .expect("follow-up download must succeed immediately");
        assert_eq!(got, good_sha);
    }
    assert!(!is_download_active());
    assert_eq!(fs::read(&dest).unwrap(), good_body);
    assert!(part_files(tmp.path()).is_empty());
}

#[test]
fn download_slot_guard_cancels_prior_and_does_not_clear_newer_slot() {
    // Ensure clean starting state.
    assert!(!is_download_active());

    let slot_a = acquire_download_slot();
    let tok_a = slot_a.token().clone();
    assert!(is_download_active());
    assert!(!tok_a.is_cancelled());

    let slot_b = acquire_download_slot();
    let tok_b = slot_b.token().clone();
    assert!(tok_a.is_cancelled(), "new slot must cancel prior slot");
    assert!(!tok_b.is_cancelled());

    // Dropping stale slot_a must NOT clear active slot_b.
    drop(slot_a);
    assert!(is_download_active());

    drop(slot_b);
    assert!(!is_download_active());
}

#[tokio::test]
async fn set_models_dir_rejects_cache_dir_tmp_and_invalid_paths() {
    let root = persistent_tempdir();
    let data_dir = root.path().join("data");
    let cache_dir = root.path().join("cache");
    fs::create_dir_all(&data_dir).unwrap();
    fs::create_dir_all(&cache_dir).unwrap();

    let rejected_targets = [
        cache_dir.to_string_lossy().into_owned(),
        cache_dir.join("models").to_string_lossy().into_owned(),
        "/tmp".to_string(),
        "/tmp/dubs-e2e-models".to_string(),
        "/var/tmp/dubs-e2e-models".to_string(),
        "relative/models".to_string(),
        "   ".to_string(),
    ];

    for bad in rejected_targets {
        let res = set_models_dir_with_roots(
            &data_dir,
            Some(&cache_dir),
            None,
            &bad,
            ModelsDirMode::Fresh,
            None,
        )
        .await;
        assert!(res.is_err(), "expected rejection for target '{bad}'");
    }

    // Pure helper agrees on /tmp and cache_dir.
    assert!(validate_models_dir_target(Path::new("/tmp/foo"), Some(&cache_dir)).is_err());
    assert!(validate_models_dir_target(&cache_dir.join("sub"), Some(&cache_dir)).is_err());

    // Config file must never have been written.
    assert!(!data_dir.join("models-config.json").exists());
}

#[tokio::test]
async fn set_models_dir_move_use_existing_and_fresh_lifecycle() {
    let root = persistent_tempdir();
    let data_dir = root.path().join("data");
    let cache_dir = root.path().join("cache");
    let default_models = data_dir.join("models");
    let dir_moved = root.path().join("custom-moved");
    let dir_existing = root.path().join("custom-existing");
    let dir_fresh = root.path().join("custom-fresh");
    fs::create_dir_all(&default_models).unwrap();
    fs::create_dir_all(&cache_dir).unwrap();
    fs::create_dir_all(&dir_existing).unwrap();

    let weight_bytes = vec![0x55; 4096];
    fs::write(default_models.join("en-es-it-pt.tzf.gz"), &weight_bytes).unwrap();
    fs::write(dir_existing.join("already-here.gguf"), b"existing-gguf").unwrap();

    // 1. Move mode copies with SHA-256 verification and removes source.
    let res_move = set_models_dir_with_roots(
        &data_dir,
        Some(&cache_dir),
        None,
        &dir_moved.to_string_lossy(),
        ModelsDirMode::Move,
        None,
    )
    .await
    .expect("move mode should succeed");
    assert_eq!(res_move.moved_files, 1);
    assert_eq!(res_move.skipped_files, 0);
    assert!(res_move.info.is_custom);
    assert_eq!(
        fs::read(dir_moved.join("en-es-it-pt.tzf.gz")).unwrap(),
        weight_bytes
    );
    assert!(!default_models.join("en-es-it-pt.tzf.gz").exists());

    // 2. UseExisting switches without moving files and discovers existing models.
    let res_existing = set_models_dir_with_roots(
        &data_dir,
        Some(&cache_dir),
        None,
        &dir_existing.to_string_lossy(),
        ModelsDirMode::UseExisting,
        None,
    )
    .await
    .expect("use_existing mode should succeed");
    assert_eq!(res_existing.moved_files, 0);
    assert_eq!(
        res_existing.info.discovered_models,
        vec!["already-here.gguf".to_string()]
    );
    assert!(dir_moved.join("en-es-it-pt.tzf.gz").exists());

    // 3. Fresh switches to a clean directory without touching prior folders.
    let res_fresh = set_models_dir_with_roots(
        &data_dir,
        Some(&cache_dir),
        None,
        &dir_fresh.to_string_lossy(),
        ModelsDirMode::Fresh,
        None,
    )
    .await
    .expect("fresh mode should succeed");
    assert_eq!(res_fresh.moved_files, 0);
    assert!(res_fresh.info.discovered_models.is_empty());
    assert!(dir_existing.join("already-here.gguf").exists());
    assert!(dir_moved.join("en-es-it-pt.tzf.gz").exists());
}

#[tokio::test]
async fn set_models_dir_rejects_insufficient_disk_space_without_touching_files() {
    assert!(!has_enough_disk_space_given(124, 100));
    assert!(has_enough_disk_space_given(125, 100));
    assert!(!has_enough_disk_space_given(100, 100));

    let root = persistent_tempdir();
    let data_dir = root.path().join("data");
    let cache_dir = root.path().join("cache");
    let default_models = data_dir.join("models");
    let target = root.path().join("small-disk");
    fs::create_dir_all(&default_models).unwrap();
    fs::create_dir_all(&cache_dir).unwrap();

    let payload = vec![0x33; 1000];
    fs::write(default_models.join("demo.gguf"), &payload).unwrap();

    // 1.25x of 1000 bytes is 1250; override free space to 1249 -> must fail.
    let err = set_models_dir_with_roots(
        &data_dir,
        Some(&cache_dir),
        None,
        &target.to_string_lossy(),
        ModelsDirMode::Move,
        Some(1249),
    )
    .await
    .expect_err("insufficient disk space (<1.25x) must be rejected");
    assert!(err.contains("1.25"), "{err}");

    // Existing file intact, nothing moved, config untouched.
    assert_eq!(fs::read(default_models.join("demo.gguf")).unwrap(), payload);
    assert!(!target.join("demo.gguf").exists());
    assert!(!data_dir.join("models-config.json").exists());

    // Simulate genuinely full disk (0 bytes override) -> must also reject.
    let err_zero = set_models_dir_with_roots(
        &data_dir,
        Some(&cache_dir),
        None,
        &target.to_string_lossy(),
        ModelsDirMode::Move,
        Some(0),
    )
    .await
    .expect_err("0 free bytes override must be rejected");
    assert!(err_zero.contains("1.25"), "{err_zero}");
    assert!(default_models.join("demo.gguf").exists());
}

#[tokio::test]
async fn set_models_dir_handles_readonly_and_unmounted_targets_without_corrupting_config() {
    let root = persistent_tempdir();
    let data_dir = root.path().join("data");
    let cache_dir = root.path().join("cache");
    let good_dir = root.path().join("good-models");
    fs::create_dir_all(&data_dir).unwrap();
    fs::create_dir_all(&cache_dir).unwrap();

    // Seed a valid models-config.json first.
    set_models_dir_with_roots(
        &data_dir,
        Some(&cache_dir),
        None,
        &good_dir.to_string_lossy(),
        ModelsDirMode::Fresh,
        None,
    )
    .await
    .expect("initial good dir should succeed");
    let cfg_path = data_dir.join("models-config.json");
    let cfg_before = fs::read_to_string(&cfg_path).unwrap();

    // 1. Path whose ancestor is a regular file (simulates unmounted/impossible path).
    let file_blocker = root.path().join("not-a-dir");
    fs::write(&file_blocker, b"blocker").unwrap();
    let unmounted = file_blocker.join("models");
    let err_unmounted = set_models_dir_with_roots(
        &data_dir,
        Some(&cache_dir),
        None,
        &unmounted.to_string_lossy(),
        ModelsDirMode::Move,
        None,
    )
    .await
    .expect_err("unmounted/invalid target must fail");
    assert!(!err_unmounted.is_empty());
    assert_eq!(fs::read_to_string(&cfg_path).unwrap(), cfg_before);

    // 2. Read-only directory (skip permission check only if running as root).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let is_root = unsafe { libc::geteuid() } == 0;
        if !is_root {
            let ro_dir = root.path().join("readonly-target");
            fs::create_dir_all(&ro_dir).unwrap();
            let mut perms = fs::metadata(&ro_dir).unwrap().permissions();
            perms.set_mode(0o555);
            fs::set_permissions(&ro_dir, perms).unwrap();

            let err_ro = set_models_dir_with_roots(
                &data_dir,
                Some(&cache_dir),
                None,
                &ro_dir.to_string_lossy(),
                ModelsDirMode::Fresh,
                None,
            )
            .await
            .expect_err("read-only target must fail");
            assert!(err_ro.contains("read-only"), "{err_ro}");
            assert_eq!(fs::read_to_string(&cfg_path).unwrap(), cfg_before);

            // Restore permissions so tempdir cleanup succeeds.
            let mut restore = fs::metadata(&ro_dir).unwrap().permissions();
            restore.set_mode(0o755);
            fs::set_permissions(&ro_dir, restore).unwrap();
        }
    }
}

#[test]
fn delete_model_refuses_bundled_tinyasr_and_path_traversal() {
    let root = persistent_tempdir();
    let user_dir = root.path().join("user-models");
    let bundled_dir = root.path().join("bundled-models");
    fs::create_dir_all(&user_dir).unwrap();
    fs::create_dir_all(&bundled_dir).unwrap();

    let bundled_file = bundled_dir.join("en-es-it-pt.tzf.gz");
    let bundled_lid = bundled_dir.join("tinylid.bin.gz");
    let user_file = user_dir.join("custom-user.gguf");
    fs::write(&bundled_file, b"bundled-tinyasr").unwrap();
    fs::write(&bundled_lid, b"bundled-lid").unwrap();
    fs::write(&user_file, b"user-weights").unwrap();

    // 1. Explicit bundled: prefix refused.
    let err1 = delete_model_from_dirs("bundled:en-es-it-pt.tzf.gz", &user_dir, Some(&bundled_dir))
        .expect_err("bundled: prefix must be refused");
    assert!(err1.contains("read-only"), "{err1}");

    // 2. Bare bundled filename refused when no user copy exists.
    let err2 = delete_model_from_dirs("en-es-it-pt.tzf.gz", &user_dir, Some(&bundled_dir))
        .expect_err("bare bundled filename must be refused");
    assert!(err2.contains("read-only"), "{err2}");

    // 3. Relative parent traversal attempting to escape into bundled-models refused.
    let err3 = delete_model_from_dirs(
        "../bundled-models/en-es-it-pt.tzf.gz",
        &user_dir,
        Some(&bundled_dir),
    )
    .expect_err("path traversal must be refused");
    assert!(err3.contains("traversal"), "{err3}");

    // 4. Absolute path refused.
    let err4 = delete_model_from_dirs(
        &bundled_file.to_string_lossy(),
        &user_dir,
        Some(&bundled_dir),
    )
    .expect_err("absolute path must be refused");
    assert!(err4.contains("absolute"), "{err4}");

    assert!(bundled_file.exists(), "bundled model must remain intact");
    assert!(bundled_lid.exists(), "bundled LID must remain intact");

    // 5. Legitimate user-installed model deletes cleanly.
    delete_model_from_dirs("custom-user.gguf", &user_dir, Some(&bundled_dir))
        .expect("user model deletion should succeed");
    assert!(!user_file.exists());
    assert!(bundled_file.exists());
}
