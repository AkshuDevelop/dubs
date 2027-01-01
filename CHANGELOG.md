# Changelog

All notable changes to DUBS are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.1.0] - 2027-01-01

Polish and onboarding release bringing a brand-new original icon, always-visible animated caption previews, real app screenshots, and a streamlined beginner-friendly README.

### Added

- **New original DUBS icon**: Replaced legacy artwork across the desktop app, Linux/Windows bundles, and web assets with a clean, watermark-free DUBS icon (`dubs-icon.svg` and `dubs-logo.png`).
- **Real app screenshots & refreshed README**: Added four dark-mode screenshots under `docs/screenshots/` (`hero-overview.png`, `caption-templates.png`, `model-hub.png`, `review-and-safezone.png`) and rewrote `README.md` with plain-English guides and a quick model picker.

### Changed

- **Always-visible animated caption previews**: All 28 built-in caption templates now render live sample text (`"Your story starts right here."`) immediately with smooth CSS animations even before loading audio or generating subtitles.
- **Included v1.0.2 reliability fixes**: Carries forward zero-drift frame-boundary timing, aspect-ratio-aware safe caption margins, the clear `RAM: <N> MB` status pill with idle auto-free, and the mandatory Review & Edit gate before sending clips to DaVinci Resolve.

## [1.0.2] - 2027-01-01

UX, timing, aspect-ratio, and caption-review release fixing five critical root causes across the React UI, Rust transcription engine, and DaVinci Resolve Lua bridge.

### Fixed

- **Memory Pill UX (`memory-pill.tsx`, `memory-pill-format.ts`)**: Replaced ambiguous display with `RAM: <N> MB` (or GB) plus a status badge (`Idle` or short model name), visibility-aware `2500 ms` polling, and a click-to-open popover showing RSS, loaded model status, idle auto-free timeout, and an explicit `"Free RAM / VRAM"` action.
- **Aspect-ratio detection & safe caption bounds (`autosubs_core.lua`, `caption_style.lua`, `project-aspect.ts`, `cps-utils.ts`)**: Added `classify_aspect_ratio` / `read_timeline_geometry()` (handling 9:16, 1:1, 4:5, and 16:9), enforced `max_layout_width` / `clamp_safe_bounds` / `WordWrap=1` and long-word wrapping in Lua, and added matching frontend safe margins and `wrapToSafeMargin`.
- **Zero-drift timing & frame-boundary snapping (`tinyasr.rs`, `transcribe_cpp.rs`, `formatting.rs`, `timecode.lua`)**: Anchored and monotonically clamped word/segment timestamps with zero overlap, added a `0.45s` readability floor in `schedule_cues`, preserved real word timestamps on cue splits, and added `snap_frame` / `snap_cue` in Lua for zero-drift snapping across 23.976/24/25/29.97/30/60 fps.
- **Upfront animated caption templates (`preset-preview-grid.tsx`, `setup-pane.tsx`)**: Mounted a category-filtered grid rendering all 28 built-in presets upfront with GPU-composited CSS animations matching preset motion/highlight settings and `prefers-reduced-motion: reduce` support.
- **Mandatory Review & Edit gate before Resolve (`TranscriptionRunContext.tsx`, `subtitles-pane.tsx`)**: Disabled automatic timeline send (`AUTO_SEND_TO_TIMELINE = false`) and added a prominent `Send to DaVinci Resolve Timeline` action (plus `Update Existing Clips` after sending).

## [1.0.1] - 2027-01-01

Hardening and bug-fix release adding a 9-layer end-to-end verification suite, fixing embedded frontend loading on Linux release builds, polishing TinyASR transcription output, and updating model presentation and theming.

### Added

- **9-layer E2E hardening suite**: Added automated tests across audio ingestion (`e2e_audio.rs`), ASR engines and C++ FFI safety (`e2e_engines.rs`), storage migration and mock-HTTP downloads (`e2e_storage.rs`), RAM/VRAM and disk GC concurrency (`e2e_gc.rs`), DaVinci Resolve Free/Studio Lua bridge and timecode matrix (`e2e_resolve_bridge.lua`), and frontend invariants (`e2e_frontend.test.ts`).
- **CI E2E coverage**: Updated `.github/workflows/frontend-tests.yml` to run full workspace Rust E2E tests (with `ffmpeg`, `espeak-ng`, and `luajit`), `e2e_resolve_bridge.lua`, Lua bytecode checks, Arch packaging syntax checks, frontend tests, and `build:web`.
- **Dark mode default & theme toggle**: Set dark mode as the default theme in `App.tsx` with a Sun/Moon toggle in `settings-actions.tsx`.

### Changed

- **Model naming & recommended sorting**: Updated `models.ts` to fall back cleanly to `models.json` `info.displayName` / `info.bestFor` metadata and rank `recommended` models by `accuracy * 0.6 + speed * 0.4`.
- **Resolve launch hints across all 8 locales**: Updated `gettingStarted.resolveNote.autosubs` and `titlebar.resolve.tooltip.openResolve` across `de`, `en`, `es`, `fr`, `ja`, `ko`, `ru`, and `zh` to reference `Workspace → Scripts → Utility → DUBS`.

### Fixed

- **Black-screen release build fix (`custom-protocol`)**: Explicitly enabled `custom-protocol` in `.github/workflows/package.yml` (`--features "linux custom-protocol"` and `--features "windows custom-protocol"`) alongside `packaging/arch/PKGBUILD` so release binaries always serve the embedded frontend bundle.
- **TinyASR nested snapshot & word-spacing fixes**: Fixed nested Hugging Face snapshot lookup, multi-pack disambiguation, and leading-space word boundaries in `tinyasr.rs` and `transcribe_cpp.rs` so recognized words are properly spaced instead of concatenated.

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
