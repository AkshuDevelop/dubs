# Changelog

All notable changes to DUBS are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2027-01-01

Initial Linux-first release of **DUBS** — a fast, lightweight, Zero Whisper subtitle tool for DaVinci Resolve Free and Studio, forked from [tmoroney/auto-subs](https://github.com/tmoroney/auto-subs).

### Added

- **Pure-Rust TinyASR engine (`tinyasr`)**: Bundled offline starter model plus 38 downloadable language packs covering 75 languages (Apache-2.0), grouped in a collapsible **TinyASR 75-Language Packs** section in the models view.
- **`transcribe-cpp` v0.6.0 backend**: Integrated 14 GGUF speech-to-text models with string model IDs, hardware fit badges, and clickable model metadata cards.
- **Resource & storage management**: Added `ModelCache`, `MemoryWatchdog`, `StorageGC`, and a live RAM/VRAM status pill for bounded memory and disk usage.
- **Caption presets & mid-timeline styling**: Added 28 cross-platform caption presets with style cascade, JSON preset pack import/export, and mid-timeline style switching wired to DaVinci Resolve Lua.
- **Creator productivity tools**: Added hardware auto-tuner, silence and filler-word detector, bilingual dual-line subtitle support, CPS indicator, and broadcast/social safe-zone overlays (`SafeZoneOverlay` and `DubsToolbar`).
- **Arch Linux packaging & Wayland launcher**: Added AUR-ready `packaging/arch/PKGBUILD`, `packaging/arch/dubs.install`, and `packaging/arch/dubs-launcher` (exports `WEBKIT_DISABLE_DMABUF_RENDERER=1` on Wayland sessions unless already set).
- **Linux-first GitHub Actions release matrix**: Rebuilt `.github/workflows/package.yml` to produce Arch Linux `.pkg.tar.zst`, Debian/Ubuntu `.deb`, Fedora/openSUSE `.rpm`, `.AppImage`, and optional Windows NSIS installers (`continue-on-error: true`).
- **Attribution & license files**: Added `NOTICE` and `THIRD_PARTY_LICENSES.md` alongside `LICENSE`.

### Changed

- **Rebranded project to DUBS**: Updated package identifiers, desktop entries, Resolve script naming (`DUBS.lua`), and documentation links for `https://github.com/AkshuDevelop/dubs`.
- **Resolve Free & Studio script discovery**: Updated `resolve_scripts.rs` to auto-sync `DUBS.lua` to `~/.local/share/DaVinciResolve/Fusion/Scripts/Utility/DUBS.lua` on Linux when `/opt/resolve` is absent or read-only (supporting Flatpak, Distrobox, and custom prefixes).
- **Persistent model storage**: Replaced OS cache storage (`app_cache_dir()`) with persistent, user-configurable `app_data_dir/models` storage so downloaded models are not unexpectedly evicted.
- **CI & release configuration**: Updated `.github/workflows/frontend-tests.yml` and added tuned release profile settings in `AutoSubs-App/src-tauri/Cargo.toml`.
- **Repository housekeeping**: Removed upstream funding/codeowner/stale release-note metadata and added `antigravity_plan.md` to `.gitignore`.

### Removed

- **Whisper backend**: Completely removed Whisper transcription code and dependencies (Zero Whisper).
- **Adobe integration**: Removed Adobe Premiere Pro / After Effects CEP extension and bridge code.
- **macOS support**: Removed macOS-specific platform code, CoreML paths, and packaging workflows.
- **Auto-Emoji feature**: Removed automatic emoji insertion from caption processing.
- **Built-in auto-updater**: Removed the Tauri updater plugin and `.github/workflows/generate-updater-json.yml`.
- **Bundled Noto fonts**: Removed bundled Noto font assets from the application resources.
- **Stale upstream files**: Removed `.github/FUNDING.yml`, `.github/CODEOWNERS` (pointing to `tmoroney`), and legacy `release-notes.md` referencing Whisper and macOS.

### Fixed

- **Default-font language fallback (`font_fallback.lua:317`)**: Fixed `M.maybe_override` passing undefined `lang` instead of `language` to `M.pick_fallback(language, installed)`, which previously caused language fallback on the default font to silently return `nil`.
- **Ephemeral model downloads**: Fixed downloaded models being stored under `app_cache_dir()` by migrating model storage to persistent `app_data_dir/models` with user-configurable path support.
- **Wayland WebKitGTK rendering**: Mitigated DMABUF renderer issues on Wayland sessions via `dubs-launcher`.
