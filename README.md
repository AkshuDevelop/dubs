<div align="center">

<img src="AutoSubs-App/public/dubs-icon.svg" alt="DUBS" width="96" />

<h1><strong>DUBS</strong></h1>

<p><em>Fast, free AI subtitles made strictly for DaVinci Resolve — no Whisper, no bloat.</em></p>

<p>
  <img alt="Platforms" src="https://img.shields.io/badge/Arch%20Linux%20%7C%20Linux%20%7C%20Windows-1793d1?style=flat-square&logo=linux&logoColor=white" />
  <img alt="DaVinci Resolve" src="https://img.shields.io/badge/DaVinci%20Resolve-Free%20%26%20Studio-e11d48?style=flat-square" />
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-f59e0b?style=flat-square" /></a>
  <a href="https://github.com/AkshuDevelop/dubs/releases/latest"><img alt="Latest Release" src="https://img.shields.io/github/v/release/AkshuDevelop/dubs?style=flat-square&label=release&color=3b82f6" /></a>
</p>

<br />

<img src="docs/screenshots/hero-overview.png" alt="DUBS workspace overview" width="100%" />

</div>

---

<table>
  <tr>
    <td width="50%" align="center" valign="top">
      <img src="docs/screenshots/caption-templates.png" alt="Caption templates gallery" width="100%" /><br />
      <sub><strong>28 Animated Caption Templates</strong> — Preview every style live with sample text before you transcribe.</sub>
    </td>
    <td width="50%" align="center" valign="top">
      <img src="docs/screenshots/model-hub.png" alt="Model Hub" width="100%" /><br />
      <sub><strong>Smart Model Hub</strong> — See what runs smoothly on your PC with Instant, Smooth, and Heavy badges.</sub>
    </td>
  </tr>
  <tr>
    <td colspan="2" align="center" valign="top">
      <img src="docs/screenshots/review-and-safezone.png" alt="Review and safe-zone guides" width="85%" /><br />
      <sub><strong>Review &amp; Safe-Zone Guides</strong> — Spot filler words, check reading speed, and frame captions safely for Shorts or YouTube.</sub>
    </td>
  </tr>
</table>

---

## Why use DUBS?

- **100% offline & private:** Your audio never leaves your computer — zero accounts, subscriptions, or cloud fees.
- **Ready on first launch:** Ships with a fast, tiny starter model built in so you can transcribe immediately.
- **Free & Studio friendly:** Works identically in both DaVinci Resolve Free and Studio.
- **Easy on your PC:** Shows live RAM usage and automatically frees memory when idle.
- **Built for Linux & Windows:** Clean native packages with Vulkan GPU support and zero clutter.

---

## 3-Step Quick Start

### 1. Install DUBS

Download the latest build from [Releases](https://github.com/AkshuDevelop/dubs/releases/latest):

- **Arch Linux** (`.pkg.tar.zst`):
  ```bash
  sudo pacman -U dubs-*.pkg.tar.zst
  ```
- **Ubuntu / Debian** (`.deb`):
  ```bash
  sudo apt install ./dubs_*_amd64.deb
  ```
- **Fedora / openSUSE** (`.rpm`):
  ```bash
  sudo dnf install ./dubs-*.x86_64.rpm
  ```
- **Portable Linux** (`.AppImage`):
  ```bash
  chmod +x DUBS-*.AppImage && ./DUBS-*.AppImage
  ```
- **Windows:** Run **`DUBS-Setup.exe`**.

### 2. Launch from DaVinci Resolve

Open your timeline in DaVinci Resolve, then click:

**Workspace &rarr; Scripts &rarr; Utility &rarr; DUBS**

### 3. Transcribe, review, and send

Pick a style, click **Transcribe**, tweak any words you like, and press **Send to DaVinci Resolve Timeline**.

---

## Which model should I pick?

| Need | Recommended Model | Size | Speed |
| :--- | :--- | :---: | :--- |
| **Tiny / Instant** | `TinyASR (en-es-it-pt)` *(bundled)* | 30.7 MB | Instant on any CPU |
| **Balanced English** | `Parakeet Unified English 0.6B` | 697 MB | Fast on CPU or GPU |
| **Best Multilingual** | `Parakeet TDT 0.6B v3` *(25 languages)* | 705 MB | Fast on CPU or GPU |
| **Maximum Accuracy** | `Qwen3-ASR 1.7B` *(30 languages)* | 1.41 GB | Best with GPU |

<details>
<summary>See all 52 models</summary>

| Model | Engine | Size | RAM | Languages | License |
| :--- | :--- | :---: | :---: | :--- | :--- |
| TinyASR (en-es-it-pt) *(bundled)* | TinyASR | 30.7MB | ~250 MB | en, es, it, pt | Apache-2.0 |
| TinyASR (hi-mr-ur) | TinyASR | 30.4MB | ~250 MB | hi, mr, ur | Apache-2.0 |
| TinyASR (ta-te-kn-ml) | TinyASR | 37.0MB | ~250 MB | ta, te, kn, ml | Apache-2.0 |
| TinyASR (gu-bn-pa-si-or-as) | TinyASR | 36.5MB | ~250 MB | gu, bn, pa, si, or, as | Apache-2.0 |
| TinyASR (bn) | TinyASR | 34.2MB | ~250 MB | bn | Apache-2.0 |
| TinyASR (zh) | TinyASR | 35.5MB | ~250 MB | zh | Apache-2.0 |
| TinyASR (yue) | TinyASR | 37.9MB | ~250 MB | yue | Apache-2.0 |
| TinyASR (ja) | TinyASR | 37.0MB | ~250 MB | ja | Apache-2.0 |
| TinyASR (ko) | TinyASR | 36.0MB | ~250 MB | ko | Apache-2.0 |
| TinyASR (fr-de) | TinyASR | 30.8MB | ~250 MB | fr, de | Apache-2.0 |
| TinyASR (ar) | TinyASR | 29.8MB | ~250 MB | ar | Apache-2.0 |
| TinyASR (en-ru-uk) | TinyASR | 31.9MB | ~250 MB | en, ru, uk | Apache-2.0 |
| TinyASR (id-ms) | TinyASR | 29.9MB | ~250 MB | id, ms | Apache-2.0 |
| TinyASR (vi) | TinyASR | 35.1MB | ~250 MB | vi | Apache-2.0 |
| TinyASR (th-lo) | TinyASR | 35.1MB | ~250 MB | th, lo | Apache-2.0 |
| TinyASR (tr-az) | TinyASR | 29.9MB | ~250 MB | tr, az | Apache-2.0 |
| TinyASR (nl-sv-no-da-is-af) | TinyASR | 36.5MB | ~250 MB | nl, sv, no, da, is, af | Apache-2.0 |
| TinyASR (pl-cs-sk) | TinyASR | 30.3MB | ~250 MB | pl, cs, sk | Apache-2.0 |
| TinyASR (bg-sr-hr-bs-sl-mk) | TinyASR | 35.1MB | ~250 MB | bg, sr, hr, bs, sl, mk | Apache-2.0 |
| TinyASR (ro-sq) | TinyASR | 35.1MB | ~250 MB | ro, sq | Apache-2.0 |
| TinyASR (hu-fi-et) | TinyASR | 36.0MB | ~250 MB | hu, fi, et | Apache-2.0 |
| TinyASR (lt-lv) | TinyASR | 35.1MB | ~250 MB | lt, lv | Apache-2.0 |
| TinyASR (el) | TinyASR | 34.2MB | ~250 MB | el | Apache-2.0 |
| TinyASR (he) | TinyASR | 36.0MB | ~250 MB | he | Apache-2.0 |
| TinyASR (fa) | TinyASR | 34.2MB | ~250 MB | fa | Apache-2.0 |
| TinyASR (en-fa) | TinyASR | 28.7MB | ~250 MB | en, fa | Apache-2.0 |
| TinyASR (en-km) | TinyASR | 28.7MB | ~250 MB | en, km | Apache-2.0 |
| TinyASR (am) | TinyASR | 35.0MB | ~250 MB | am | Apache-2.0 |
| TinyASR (be) | TinyASR | 35.1MB | ~250 MB | be | Apache-2.0 |
| TinyASR (ka-hy) | TinyASR | 35.1MB | ~250 MB | ka, hy | Apache-2.0 |
| TinyASR (kk-ky) | TinyASR | 36.0MB | ~250 MB | kk, ky | Apache-2.0 |
| TinyASR (ku) | TinyASR | 35.1MB | ~250 MB | ku | Apache-2.0 |
| TinyASR (mn) | TinyASR | 35.0MB | ~250 MB | mn | Apache-2.0 |
| TinyASR (my) | TinyASR | 34.2MB | ~250 MB | my | Apache-2.0 |
| TinyASR (tg) | TinyASR | 35.0MB | ~250 MB | tg | Apache-2.0 |
| TinyASR (tk) | TinyASR | 35.1MB | ~250 MB | tk | Apache-2.0 |
| TinyASR (tt-ba) | TinyASR | 36.0MB | ~250 MB | tt, ba | Apache-2.0 |
| TinyASR (uz) | TinyASR | 32.6MB | ~250 MB | uz | Apache-2.0 |
| Parakeet TDT-CTC 110M | transcribe.cpp | 129MB | ~0.5 GB | en | CC-BY-4.0 |
| Canary 180M Flash | transcribe.cpp | 208MB | ~0.7 GB | en, de, es, fr | CC-BY-4.0 |
| Cohere Transcribe 2 Nano | transcribe.cpp | 503MB | ~1.5 GB | 14 languages | Apache-2.0 |
| Granite Speech 5.0 470M TurboCTC | transcribe.cpp | 482MB | ~1.5 GB | en | Apache-2.0 |
| Parakeet TDT 0.6B v2 | transcribe.cpp | 696MB | ~2.0 GB | en | CC-BY-4.0 |
| Parakeet Unified English 0.6B | transcribe.cpp | 697MB | ~2.0 GB | en | CC-BY-4.0 |
| Parakeet TDT 0.6B v3 | transcribe.cpp | 705MB | ~2.0 GB | 25 languages | CC-BY-4.0 |
| Parakeet Ultra | transcribe.cpp | 706MB | ~2.0 GB | 25 languages | CC-BY-4.0 |
| Qwen3-ASR 0.6B | transcribe.cpp | 811MB | ~2.5 GB | 30 languages | Apache-2.0 |
| Parakeet Multitalker English | transcribe.cpp | 833MB | ~2.5 GB | en | CC-BY-4.0 |
| Canary 1B v2 | transcribe.cpp | 1.07GB | ~3.5 GB | 25 languages | CC-BY-4.0 |
| Qwen3-ASR 1.7B | transcribe.cpp | 1.41GB | ~5.0 GB | 30 languages | Apache-2.0 |
| Canary-Qwen 2.5B | transcribe.cpp | 1.85GB | ~5.5 GB | en | CC-BY-4.0 |
| Cohere Transcribe 2 | transcribe.cpp | 1.55GB | ~5.5 GB | 14 languages | Apache-2.0 |

</details>

---

## Features at a glance

- **Live caption previews** — Browse all 28 animated templates with sample text right away.
- **Mid-timeline style switching** — Mix and match caption styles inside the same edit.
- **Review & edit before sending** — Fix typos and timing before anything touches your Resolve timeline.
- **Safe-zone guides** — Keep captions inside **9:16**, **16:9**, and **Broadcast** frame bounds.
- **Filler-word cleanup** — Spot dead air and filler words fast so tightening cuts is effortless.
- **Bilingual subtitles** — Preview and edit primary and translated caption lines side by side.

---

## Licenses & Credits

DUBS is MIT-licensed. See [`LICENSE`](LICENSE), [`NOTICE`](NOTICE), and [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md).

Forked from [`tmoroney/auto-subs`](https://github.com/tmoroney/auto-subs) and powered by [`dkaraush/tinyasr`](https://github.com/dkaraush/tinyasr), [`handy-computer/transcribe.cpp`](https://github.com/handy-computer/transcribe.cpp), and [`snakers4/silero-vad`](https://github.com/snakers4/silero-vad).
