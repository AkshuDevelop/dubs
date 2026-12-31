//! Lightweight Hardware Auto-Tuner probe (Linux-first with safe fallbacks).
//!
//! Reads `/proc/meminfo`, `/proc/cpuinfo`, `/dev/dri`, and optional `nvidia-smi`
//! so the Model Hub can tag every model as **Instant**, **Smooth**, or
//! **Heavy for this PC**.

use serde::Serialize;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelFit {
    Instant,
    Smooth,
    Heavy,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareProfile {
    pub total_ram_mb: u64,
    pub available_ram_mb: u64,
    pub cpu_cores: usize,
    pub has_avx2: bool,
    pub has_avx512: bool,
    pub has_neon: bool,
    pub has_gpu_accel: bool,
    pub gpu_hint: Option<String>,
}

/// Parses `MemTotal` and `MemAvailable` (in MiB) from Linux `/proc/meminfo` text.
pub fn parse_proc_meminfo(content: &str) -> (u64, u64) {
    let mut total_kb = 0u64;
    let mut avail_kb = 0u64;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
        }
    }
    (total_kb / 1024, avail_kb / 1024)
}

/// Parses SIMD capability flags from Linux `/proc/cpuinfo` text.
pub fn parse_cpu_simd(content: &str) -> (bool, bool, bool) {
    let lower = content.to_ascii_lowercase();
    let has_avx2 = lower.contains(" avx2") || lower.contains("\tavx2");
    let has_avx512 = lower.contains(" avx512f") || lower.contains("\tavx512f");
    let has_neon = lower.contains(" asimd") || lower.contains(" neon");
    (has_avx2, has_avx512, has_neon)
}

/// Classifies how comfortably a model requiring `ram_mb` will run on `profile`.
pub fn classify_model_fit(ram_mb: u64, profile: &HardwareProfile) -> ModelFit {
    let total = profile.total_ram_mb.max(1);
    if ram_mb <= 512 {
        return ModelFit::Instant;
    }
    if ram_mb <= 2048 && total >= 6144 {
        return if profile.has_gpu_accel || profile.has_avx2 {
            ModelFit::Instant
        } else {
            ModelFit::Smooth
        };
    }
    if ram_mb as f64 <= total as f64 * 0.45 && (profile.has_gpu_accel || total >= 16_384) {
        ModelFit::Smooth
    } else {
        ModelFit::Heavy
    }
}

fn detect_linux_gpu() -> (bool, Option<String>) {
    // Prefer checking render nodes in `/dev/dri` (zero subprocess overhead).
    if let Ok(entries) = fs::read_dir(Path::new("/dev/dri")) {
        let has_render = entries
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("renderD"));
        if has_render {
            return (true, Some("Vulkan/DRI GPU detected".into()));
        }
    }
    if Path::new("/dev/nvidia0").exists() {
        return (true, Some("NVIDIA GPU detected".into()));
    }
    (false, None)
}

/// Probes the current system's hardware capabilities.
pub fn probe_hardware() -> HardwareProfile {
    let cpu_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);

    #[cfg(target_os = "linux")]
    {
        let (total_ram_mb, available_ram_mb) = fs::read_to_string("/proc/meminfo")
            .map(|c| parse_proc_meminfo(&c))
            .unwrap_or((8192, 4096));
        let (has_avx2, has_avx512, has_neon) = fs::read_to_string("/proc/cpuinfo")
            .map(|c| parse_cpu_simd(&c))
            .unwrap_or((false, false, false));
        let (has_gpu_accel, gpu_hint) = detect_linux_gpu();
        return HardwareProfile {
            total_ram_mb,
            available_ram_mb,
            cpu_cores,
            has_avx2,
            has_avx512,
            has_neon,
            has_gpu_accel,
            gpu_hint,
        };
    }

    #[cfg(not(target_os = "linux"))]
    {
        HardwareProfile {
            total_ram_mb: 8192,
            available_ram_mb: 4096,
            cpu_cores,
            has_avx2: cfg!(target_arch = "x86_64"),
            has_avx512: false,
            has_neon: cfg!(target_arch = "aarch64"),
            has_gpu_accel: true,
            gpu_hint: Some("System GPU".into()),
        }
    }
}

#[tauri::command]
pub fn get_hardware_profile() -> HardwareProfile {
    probe_hardware()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_meminfo_correctly() {
        let sample = "MemTotal:       16384000 kB\nMemFree:         2048000 kB\nMemAvailable:   10240000 kB\n";
        let (total, avail) = parse_proc_meminfo(sample);
        assert_eq!(total, 16000);
        assert_eq!(avail, 10000);
    }

    #[test]
    fn parses_cpuinfo_simd_flags() {
        let sample = "flags\t\t: fpu sse4_2 avx2 avx512f fma\n";
        let (avx2, avx512, neon) = parse_cpu_simd(sample);
        assert!(avx2);
        assert!(avx512);
        assert!(!neon);
    }

    #[test]
    fn classifies_model_fit_accurately() {
        let laptop = HardwareProfile {
            total_ram_mb: 8192,
            available_ram_mb: 4096,
            cpu_cores: 8,
            has_avx2: true,
            has_avx512: false,
            has_neon: false,
            has_gpu_accel: false,
            gpu_hint: None,
        };
        assert_eq!(classify_model_fit(256, &laptop), ModelFit::Instant);
        assert_eq!(classify_model_fit(2048, &laptop), ModelFit::Instant);
        assert_eq!(classify_model_fit(5632, &laptop), ModelFit::Heavy);

        let workstation = HardwareProfile {
            total_ram_mb: 32768,
            available_ram_mb: 24576,
            cpu_cores: 16,
            has_avx2: true,
            has_avx512: false,
            has_neon: false,
            has_gpu_accel: true,
            gpu_hint: Some("Vulkan/DRI GPU detected".into()),
        };
        assert_eq!(classify_model_fit(5632, &workstation), ModelFit::Smooth);
    }
}
