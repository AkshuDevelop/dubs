# Third-Party Licenses & Model Attributions

DUBS itself is licensed under the **MIT License** (see [`LICENSE`](LICENSE)), preserving the upstream copyright notice for **Tom Moroney / AutoSubs** alongside **AkshuDevelop**.

This document lists the open-source libraries, inference engines, and bundled or downloadable model weights used by DUBS.

---

## Core Upstream & Inference Engines

| Component | Source | License | Notes |
| :--- | :--- | :--- | :--- |
| **AutoSubs** | https://github.com/tmoroney/auto-subs | **MIT** | Original upstream codebase (`Copyright (c) 2023 Tom Moroney`) |
| **tinyasr** | https://github.com/dkaraush/tinyasr | **Apache-2.0** | Pure-Rust SIMD ASR engine + `tinylid` language detection |
| **transcribe.cpp** | https://github.com/handy-computer/transcribe.cpp | **MIT** | Unified GGUF ASR engine (Vulkan / CUDA / tinyBLAS CPU) |
| **Silero VAD** | https://github.com/snakers4/silero-vad | **MIT** | Voice Activity Detection (`silero_vad.onnx.gz`) |
| **Tauri** | https://github.com/tauri-apps/tauri | **Apache-2.0 OR MIT** | Desktop shell & IPC runtime |
| **ONNX Runtime (`ort`)** | https://github.com/pykeio/ort | **Apache-2.0 OR MIT** | Used solely for VAD, optional MMS aligner, and diarization |

---

## Bundled Offline Model Weights

These weights are shipped inside the installer (`src-tauri/resources/bundled-models/`) so DUBS works offline immediately after installation:

| File | Source | License |
| :--- | :--- | :--- |
| `en-es-it-pt.tzf.gz` | `TelegramMessenger/TinyASR` (Hugging Face) | **Apache-2.0** |
| `tinylid.bin.gz` | `TelegramMessenger/TinyASR` (Hugging Face) | **Apache-2.0** |
| `silero_vad.onnx.gz` | `snakers4/silero-vad` | **MIT** |

---

## Optional Downloadable Model Weights

Users download these on demand into their chosen persistent models directory (`app_data_dir/models` by default). Weights are **not** redistributed in the DUBS source tree or installers.

### TinyASR Language Packs (38 packs / 75 languages)

| Model Family | Source | License |
| :--- | :--- | :--- |
| TinyASR `*.tzf.gz` packs | https://huggingface.co/TelegramMessenger/TinyASR | **Apache-2.0** |

### `transcribe-cpp` GGUF Models (14 models)

GGUF quantizations hosted under https://huggingface.co/handy-computer:

| Model ID(s) | Upstream Author / Family | Upstream License |
| :--- | :--- | :--- |
| `parakeet-tdt_ctc-110m` | NVIDIA Parakeet | **CC-BY-4.0** |
| `parakeet-tdt-0.6b-v2` | NVIDIA Parakeet | **CC-BY-4.0** |
| `parakeet-unified-en-0.6b` | NVIDIA Parakeet | **CC-BY-4.0** |
| `parakeet-tdt-0.6b-v3` | NVIDIA Parakeet | **CC-BY-4.0** |
| `parakeet-ultra` | NVIDIA / Handy Parakeet derivative | **CC-BY-4.0** |
| `multitalker-parakeet-streaming-0.6b-v1` | NVIDIA Parakeet | **CC-BY-4.0** |
| `canary-180m-flash` | NVIDIA Canary | **CC-BY-4.0** |
| `canary-1b-v2` | NVIDIA Canary | **CC-BY-4.0** |
| `canary-qwen-2.5b` | NVIDIA Canary-Qwen | **CC-BY-4.0** |
| `cohere-transcribe-2.0-nano` | Cohere Labs | **Apache-2.0** |
| `cohere-transcribe-2.0` | Cohere Labs | **Apache-2.0** |
| `granite-speech-5.0-470m-turboctc` | IBM Granite Speech | **Apache-2.0** |
| `qwen3-asr-0.6b` | Alibaba Qwen | **Apache-2.0** |
| `qwen3-asr-1.7b` | Alibaba Qwen | **Apache-2.0** |

### Optional Alignment & Diarization Models

| Component | Upstream Source | License | Commercial Use Note |
| :--- | :--- | :--- | :--- |
| **Meta MMS Forced Aligner** | `facebook/mms-300m` / Meta AI | **CC-BY-NC-4.0** | **Non-commercial only.** Optional download; not bundled. Required only for word-level forced alignment on models without native token timestamps. |
| **NVIDIA Sortformer** | NVIDIA NeMo | **CC-BY-4.0** | Optional speaker diarization model |
| **pyannote.audio** | `pyannote/segmentation-3.0` / community | **MIT** | Optional lightweight speaker diarization |

---

## Apache License, Version 2.0 (Reference)

Components listed above as **Apache-2.0** are governed by the full text of the Apache License, Version 2.0:
https://www.apache.org/licenses/LICENSE-2.0

## Creative Commons Licenses (Reference)

- **CC-BY-4.0:** https://creativecommons.org/licenses/by/4.0/
- **CC-BY-NC-4.0:** https://creativecommons.org/licenses/by-nc/4.0/
