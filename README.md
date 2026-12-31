<div align="center">

<h1>DUBS</h1>

<p><strong>DaVinci Resolve Subtitles — Fast, Lightweight, Zero Whisper</strong></p>

<p>
  <a href="https://github.com/AkshuDevelop/dubs/releases/latest">
    <img alt="Latest Release" src="https://img.shields.io/github/v/release/AkshuDevelop/dubs?style=flat-square&label=release&color=3b82f6" />
  </a>
  <img alt="Platforms" src="https://img.shields.io/badge/platform-Arch%20Linux%20%7C%20Linux%20%7C%20Windows-1793d1?style=flat-square&logo=linux&logoColor=white" />
  <img alt="DaVinci Resolve" src="https://img.shields.io/badge/DaVinci%20Resolve-Free%20%26%20Studio-e11d48?style=flat-square" />
  <img alt="Engines" src="https://img.shields.io/badge/engine-TinyASR%20%2B%20transcribe.cpp-10b981?style=flat-square" />
  <a href="LICENSE">
    <img alt="MIT License" src="https://img.shields.io/badge/license-MIT-f59e0b?style=flat-square" />
  </a>
</p>

<p>
  Local-first AI subtitle generation built specifically for <strong>DaVinci Resolve Free &amp; Studio</strong>.<br />
  No cloud, no subscriptions, no Whisper bloat — works offline out of the box.
</p>

<p>
  <a href="#installation">Install</a> &bull;
  <a href="#quick-start-davinci-resolve">Quick Start</a> &bull;
  <a href="#model-matrix">Models</a> &bull;
  <a href="#feature-highlights">Features</a> &bull;
  <a href="#why-dubs">Why DUBS?</a> &bull;
  <a href="CHANGELOG.md">Changelog</a>
</p>

</div>

---

## Why DUBS?

DUBS is a focused, Linux-first fork of [tmoroney/auto-subs](https://github.com/tmoroney/auto-subs) engineered for speed, reliability, and small disk/memory footprints inside DaVinci Resolve workflows.

| Capability | DUBS | Upstream `tmoroney/auto-subs` |
| :--- | :--- | :--- |
| **Inference Stack** | **Zero Whisper** — TinyASR (SIMD CPU) + `transcribe.cpp` (GGUF) | Includes `whisper-rs` + legacy ONNX models |
| **Offline First-Run** | **Bundled TinyASR** (`en-es-it-pt` + `tinylid` + Silero VAD) ready on launch | Requires downloading a model first |
| **Model Storage** | **Persistent user-chosen folder** (`app_data_dir/models` default) | Cache-dir risk of OS cleanup / re-downloads |
| **Linux GPU Acceleration** | **Vulkan GPU** support via `transcribe.cpp` (AMD, Intel, NVIDIA) | CPU/platform-dependent legacy stacks |
| **Memory & Disk Hygiene** | **Live RAM/VRAM watchdog & Disk GC** for models and temp files | Manual cleanup |
| **Arch Linux Packaging** | **Native `PKGBUILD`** + Wayland-safe `dubs-launcher` wrapper | `.deb` / `.rpm` focus |
| **Caption Styling** | **28 cross-platform presets** (5 categories) + **mid-timeline switching** | Standard preset flow |
| **Resolve Compatibility** | **Free & Studio parity** via sandboxed Fusion Lua + auto-fallback sync | Shared cross-editor architecture |

---

## Feature Highlights

- **Mid-Timeline Caption Style Switching** — Switch caption styles mid-timeline across 28 built-in cross-platform presets organized into 5 categories: *Shorts / Reels / Viral*, *YouTube / Creator*, *Cinema / Documentary*, *Podcast / Multi-Speaker*, and *Tech / Gaming / Hooks*. Import and export shareable JSON preset packs.
- **Hardware Auto-Tuner & Model Info Cards** — Automatically probes your CPU, RAM, and GPU to show a Hardware Fit badge per model, paired with clickable info (`ⓘ`) cards displaying quantization, disk/RAM estimates, accuracy grade, timestamps, and license metadata.
- **Silence & Filler-Word Detector + Resolve Cut Markers** — Flag dead air and filler words directly in the transcript and push Resolve cut markers to tighten pacing fast.
- **Bilingual Dual-Line Subtitles** — Edit and preview primary and translated lines together for clean dual-language captions.
- **Safe-Zone Overlays** — Live preview guides for **9:16** (TikTok / Reels / Shorts), **16:9** (YouTube), and **Broadcast** title/action-safe frames.
- **Live RAM/VRAM & Disk GC** — Automatic memory watchdog unloads idle weights and lets you reclaim disk space from downloaded models and temporary files.
- **Zero Clutter** — No Auto-Emoji injection, no Adobe CEP overhead, no bundled telemetry or auto-updater nagging.

---

## Model Matrix

All models run 100% locally on your machine. Metadata below mirrors [`AutoSubs-App/models.json`](AutoSubs-App/models.json).

### TinyASR (Bundled Offline Default + Language Packs)

Pure-Rust SIMD ASR powered by [`dkaraush/tinyasr`](https://github.com/dkaraush/tinyasr) (Apache-2.0) with `tinylid` language detection and Silero VAD.

| Pack | Status | Size | RAM | Grade | Weight | Languages | Timestamps | License |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `tinyasr:en-es-it-pt` | **Bundled** | 30.7 MB | ~250 MB | B+ | Ultra-Light (CPU Instant) | `en`, `es`, `it`, `pt` | Native word timestamps + punctuation | Apache-2.0 |
| **38 TinyASR Packs** | On-demand | ~30–38 MB each | ~250 MB | B+ | Ultra-Light (CPU Instant) | **75 languages** (collapsible pack picker) | Native word timestamps + punctuation | Apache-2.0 |

### `transcribe.cpp` GGUF Models (14 Models)

Unified GGUF inference powered by [`handy-computer/transcribe.cpp`](https://github.com/handy-computer/transcribe.cpp) with **Vulkan GPU**, CUDA, or CPU fallback.

| Model | ID | Quant | Size | RAM | Grade | System Weight | Languages | Timestamps | Translation | License |
| :--- | :--- | :---: | :---: | :---: | :---: | :--- | :--- | :--- | :---: | :--- |
| **Parakeet TDT-CTC 110M** | `parakeet-tdt_ctc-110m` | `Q8_0` | 129 MB | ~0.5 GB | B+ | Ultra-Light (Any CPU) | EN (1) | Native token timestamps | — | CC-BY-4.0 |
| **Canary 180M Flash** | `canary-180m-flash` | `Q8_0` | 208 MB | ~0.7 GB | B+ | Ultra-Light (Any CPU) | EN, DE, ES, FR (4) | VAD + MMS Aligner | Yes | CC-BY-4.0 |
| **Granite Speech 5.0 470M TurboCTC** | `granite-speech-5.0-470m-turboctc` | `Q8_0` | 482 MB | ~1.5 GB | A- | Balanced (Best on GPU) | EN (1) | VAD + MMS Aligner | — | Apache-2.0 |
| **Cohere Transcribe 2 Nano** | `cohere-transcribe-2.0-nano` | `Q8_0` | 503 MB | ~1.5 GB | A- | Balanced (Any Hardware) | 14 languages | Native word timestamps | — | Apache-2.0 |
| **Parakeet TDT 0.6B v2** | `parakeet-tdt-0.6b-v2` | `Q8_0` | 696 MB | ~2.0 GB | A- | Balanced (Any Hardware) | EN (1) | Native token timestamps | — | CC-BY-4.0 |
| **Parakeet Unified English 0.6B** | `parakeet-unified-en-0.6b` | `Q8_0` | 697 MB | ~2.0 GB | A- | Balanced (Recommended EN) | EN (1) | Native token timestamps | — | CC-BY-4.0 |
| **Parakeet TDT 0.6B v3** | `parakeet-tdt-0.6b-v3` | `Q8_0` | 705 MB | ~2.0 GB | A- | Balanced (Recommended EU) | 25 languages (EU + RU/UK) | Native token timestamps | — | CC-BY-4.0 |
| **Parakeet Ultra** | `parakeet-ultra` | `Q8_0` | 706 MB | ~2.0 GB | A- | Balanced (Any Hardware) | 25 languages (EU + RU/UK) | Native token timestamps | — | CC-BY-4.0 |
| **Qwen3-ASR 0.6B** | `qwen3-asr-0.6b` | `Q8_0` | 811 MB | ~2.5 GB | A- | Balanced (CPU / GPU) | 30 languages | VAD + MMS Aligner | — | Apache-2.0 |
| **Parakeet Multitalker English** | `multitalker-parakeet-streaming-0.6b-v1` | `Q8_0` | 833 MB | ~2.5 GB | B | Balanced (CPU / GPU) | EN (1) | Native token timestamps + Overlap Diarize | — | CC-BY-4.0 |
| **Canary 1B v2** | `canary-1b-v2` | `Q8_0` | 1.07 GB | ~3.5 GB | A- | Medium-Heavy (GPU Preferred) | 25 languages (EU + RU/UK) | VAD + MMS Aligner | Yes | CC-BY-4.0 |
| **Qwen3-ASR 1.7B** | `qwen3-asr-1.7b` | `Q5_K_M` | 1.41 GB | ~5.0 GB | A | Heavy (GPU Recommended) | 30 languages | VAD + MMS Aligner | — | Apache-2.0 |
| **Cohere Transcribe 2** | `cohere-transcribe-2.0` | `Q5_K_M` | 1.55 GB | ~5.5 GB | A | Heavy (GPU Recommended) | 14 languages | Native word timestamps | — | Apache-2.0 |
| **Canary-Qwen 2.5B** | `canary-qwen-2.5b` | `Q5_K_M` | 1.85 GB | ~5.5 GB | A | Heavy (GPU Recommended) | EN (1) | VAD + MMS Aligner | — | CC-BY-4.0 |

> [!NOTE]
> Models that use `VAD + MMS Aligner` rely on the optional Meta MMS forced-alignment weights (**CC-BY-NC-4.0**, non-commercial use only). See [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md) for full weight licensing.

---

## Installation

Grab the latest build from the [Releases page](https://github.com/AkshuDevelop/dubs/releases/latest).

### Arch Linux (Recommended)

Install a prebuilt `.pkg.tar.zst` package:
```bash
sudo pacman -U dubs-*.pkg.tar.zst
```

Or build natively from [`packaging/arch/PKGBUILD`](packaging/arch/PKGBUILD):
```bash
cd packaging/arch
makepkg -si
```

Optional Vulkan GPU drivers (recommended for faster GGUF transcription):
- **AMD:** `sudo pacman -S vulkan-radeon`
- **Intel:** `sudo pacman -S vulkan-intel`
- **NVIDIA:** `sudo pacman -S nvidia-utils`

### Debian / Ubuntu (`.deb`)

```bash
sudo apt install ./dubs_*_amd64.deb
```

### Fedora / openSUSE (`.rpm`)

```bash
sudo dnf install ./dubs-*.x86_64.rpm
```

### Portable Linux (`.AppImage`)

```bash
chmod +x DUBS-*.AppImage
./DUBS-*.AppImage
```

### Windows

Download and run **`DUBS-Setup.exe`** from the [latest release](https://github.com/AkshuDevelop/dubs/releases/latest).

---

## Quick Start (DaVinci Resolve)

Works identically on **DaVinci Resolve Free** and **DaVinci Resolve Studio** — no Studio-only external scripting API required.

1. Open your project and timeline in **DaVinci Resolve**.
2. Go to **Workspace &rarr; Scripts &rarr; Utility &rarr; DUBS** to start the bridge and open DUBS.
3. Click **Transcribe** (uses bundled TinyASR offline by default, or any downloaded GGUF model), review/style captions, and send them back to your timeline.

> [!TIP]
> **Wayland users:** The desktop entry launches DUBS through `dubs-launcher`, which automatically sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` on Wayland sessions (unless you already set it) to prevent blank windows and WebKitGTK compositing glitches.
>
> **Custom/Flatpak/read-only `/opt/resolve`:** On Linux, DUBS automatically falls back to syncing `DUBS.lua` into `~/.local/share/DaVinciResolve/Fusion/Scripts/Utility/DUBS.lua`. See [docs/arch-linux.md](docs/arch-linux.md) for extra Linux notes.

---

## License & Acknowledgments

DUBS is released under the **MIT License** — see [`LICENSE`](LICENSE), [`NOTICE`](NOTICE), and [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md).

Built on the shoulders of:
- [`tmoroney/auto-subs`](https://github.com/tmoroney/auto-subs) — Original upstream AutoSubs application (MIT)
- [`dkaraush/tinyasr`](https://github.com/dkaraush/tinyasr) — Pure-Rust SIMD ASR engine and `tinylid` language detection (Apache-2.0)
- [`handy-computer/transcribe.cpp`](https://github.com/handy-computer/transcribe.cpp) — Unified GGUF transcription engine with Vulkan / CUDA / CPU backends (MIT)
- [`snakers4/silero-vad`](https://github.com/snakers4/silero-vad) — Voice Activity Detection (MIT)
