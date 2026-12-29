# transcribe.cpp as a speech engine (research, 2026-12-28)

The question: should Cadent adopt `transcribe.cpp`, the C++/GGUF speech engine published by
the `handy-computer` organisation, and if so as a third engine beside `faster-whisper` and
`parakeet` or as a replacement for one or both. It came up because a coding-agent desktop app
ships local dictation on it (npm `transcribe-cpp` 0.6.0 plus the catalog package
`@handy-computer/models` 0.5.0), and the untested hunch was that it could give Cadent GPU
speech on macOS and streaming transcription.

The second half of the question, which language Cadent should host the engine in, is in
[`native-host-language.md`](native-host-language.md).

**Stack context.** Cadent 0.7.0 at `a78c197`: faster-whisper on CTranslate2 and Parakeet
through `onnx-asr` on ONNX Runtime (DirectML on Windows, a CUDA 13 pack on Linux, CPU on macOS),
cleanup on `llama-cpp-python` (the Vulkan wheel on Windows and Linux, a Metal source build on
macOS), frozen with PyInstaller. The engine was read at tag
[`v0.6.0`](https://github.com/handy-computer/transcribe.cpp/tree/v0.6.0) (`fcdf11ce`,
2026-12-07); links below marked **E** are paths under that tag. Wheel contents were inspected by
downloading and unzipping the artifacts, as `linux-gpu-runtimes.md` did.

**What was measured, and where.** Everything under "measured here" ran on q: AMD Ryzen
Embedded V1500B (Zen 1, 4 cores / 8 threads), 31 GB, Arch Linux, glibc 2.44, CPU only. The box
sat at a load average of 8 to 14 throughout, so the timings are ratios between two things run in
the same minute, not benchmarks. Commands are in §8. Nothing was measured on Metal, CUDA, Vulkan
or Windows.

**Naming.** Libraries, packages and model publishers are named and linked. Other dictation
apps are described, not named, following the convention `vocab-biasing.md` records.

## Verdict

**Build the prototype, as a third engine, on macOS first. Do not replace an engine yet.**

- The macOS hunch holds on the sources: the default macOS arm64 wheel is 2.8 MB, carries Metal
  with nothing to install, and the project's own bench has Metal 3 to 5 times faster than its
  CPU path on Apple silicon (§3, §4). Nothing Cadent ships today reaches the GPU for speech on
  macOS (ADR 0003).
- The streaming hunch holds only for other models. The engine has a streaming API, but none of
  the models Cadent offers streams through it; the ones that do carry different licences (§5).
- It is not yet a replacement. On the one like-for-like run available here its CPU path was
  slower than ONNX Runtime's for Parakeet (§4), half of Cadent's listed rows are distil-whisper
  models its catalog does not carry (§4), it has no beam search (§5), and whether it can share a
  Windows process with `llama-cpp-python` is unproven (§6).
- If the measurements in §9 come back well, the replacement worth making is **Parakeet's ONNX
  Runtime path**, not faster-whisper: that is the one that removes a GPU pack edition, a driver
  floor and a 335 MB runtime (§7).

## 1. What it is

| | |
|---|---|
| Repository | [`handy-computer/transcribe.cpp`](https://github.com/handy-computer/transcribe.cpp), created 2026-04-07, 2,372 stars, 227 forks, 53 open issues and 53 open PRs (GitHub API, 2026-12-28) |
| Licence | MIT; vendors ggml (MIT), miniz (MIT) and a translation of Silero VAD's segmenter (MIT) ([E `THIRD-PARTY-LICENSES.md`](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/THIRD-PARTY-LICENSES.md)) |
| Built on | ggml, vendored at a pinned upstream commit with six downstream patches ([E `ggml/UPSTREAM`](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/ggml/UPSTREAM)). It is **not** built on whisper.cpp: Whisper is one of 16 model families it reimplements ([E `README.md` L3](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/README.md#L3)), with whisper.cpp as the "primary cross-check" reference ([E `whisper.md` L28](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/porting/families/whisper.md#L28)) |
| Shape | One C header (`include/transcribe.h`, 2,914 lines), C++17 internals, CMake |
| Releases | 30 tagged versions from 0.0.1 (June 2026) to 0.6.0 (2026-12-07); nine since 2026-10-03. One tag publishes to PyPI, npm, crates.io and GitHub Releases together ([E `RELEASING.md`](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/RELEASING.md)) |
| Who writes it | One person: 579 of the 602 commits are by the same author and nobody else has more than two (`git log`). The same person is the sole owner of the crates and the npm package |
| Backing | The README credits Mozilla AI's BiR Program, Hugging Face (model storage), Modal (GPU credits for WER runs) and Blacksmith (CI runners) ([E `README.md` L263](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/README.md#L263)) |

**Who ships it.** The author's own dictation app (about 44,000 stars, `transcribe-cpp = 0.6.0`
for every model), a second dictation app of about 12,000 stars that pins `=0.6.0` and carries
five of its own patches on a fork, and the coding-agent app that prompted this note. The Rust
crate has 323,381 downloads
([crates.io API](https://crates.io/api/v1/crates/transcribe-cpp)); the
`parakeet-unified-en-0.6b` GGUF repo alone shows 2.1 million
([HF API](https://huggingface.co/api/models/handy-computer/parakeet-unified-en-0.6b-gguf)).
The survey is in `native-host-language.md` §3.

**How mature.** Young and moving fast, with unusually careful release engineering for its age
and a bus factor of one.

- It is pre-1.0 and breaks on minor versions. There are migration guides for 0.2 and 0.4, and a
  binding refuses to load a native library whose version or header hash differs from its own
  ([E `docs/bindings.md` L28](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/bindings.md#L28)).
  A pin is exact, and an upgrade is a deliberate act.
- The Python package still declares `Development Status :: 1 - Planning`, and its README still
  says wheels are not published, which is stale
  ([E `bindings/python/pyproject.toml` L18](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/bindings/python/pyproject.toml#L18)).
- The largest dictation app on it and the coding-agent app both run the engine in a child
  process, because a GPU driver fault or a ggml assertion aborts the process it is in. That is
  a statement about how much they trust it in-process (§6).

## 2. How a Python app can call it

There is an official Python binding, and it is pure `ctypes` over the same C ABI every other
binding uses.

| Route | Exists | Notes |
|---|---|---|
| Python package | [`transcribe-cpp` 0.6.0 on PyPI](https://pypi.org/project/transcribe-cpp/), `py3-none-any`, 53 KB, `requires-python >=3.9` | "The binding is ctypes-only, so there is no per-version compiled extension" ([E `pyproject.toml` L10](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/bindings/python/pyproject.toml#L10)). It hard-depends on `transcribe-cpp-native==0.6.0.*` |
| C API through `ctypes`/`cffi` | Yes, a shared `libtranscribe` with a stable-by-hash C surface | What the official binding already is; writing a second one gains nothing |
| CLI | `transcribe-cli` builds from source; **no prebuilt CLI binary** is among the 13 release assets (`gh api repos/handy-computer/transcribe.cpp/releases/tags/v0.6.0`) | |
| Server binary | Not documented | |
| Node, Rust, Swift | Official bindings ([E `README.md` L229](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/README.md#L229)) | See `native-host-language.md` §1 |

### Prebuilt binaries

`transcribe-cpp-native` on PyPI
([JSON API](https://pypi.org/pypi/transcribe-cpp-native/json)), wheels downloaded and unzipped
here:

| Platform | Wheel | Download | Unpacked | Backends inside |
|---|---|---|---|---|
| Windows x64 | `win_amd64` | 18.3 MB | 55 MB | nine CPU tier DLLs (`x64` to `icelake`) + `ggml-vulkan.dll` (43 MB) |
| macOS arm64 | `macosx_11_0_arm64` | 2.8 MB | 9.5 MB | Metal (6.0 MB, shaders embedded) + one CPU library |
| Linux x64 | `manylinux_2_27_x86_64.manylinux_2_28_x86_64` | 22.9 MB | 65 MB | fourteen CPU tier modules (`x64` to `sapphirerapids`, `zen4`) + `libggml-vulkan.so` (44 MB) |
| Linux arm64, macOS x64 | also published | 18.5 MB, 1.9 MB | not unpacked | CPU + Vulkan; CPU only |

**The Linux glibc floor is 2.27, measured.** The highest versioned symbol any `.so` in the
Linux wheel requires is `GLIBC_2.27` (`objdump -T`, §8), matching the wheel tag and the
`manylinux_2_28` build image
([E root `pyproject.toml` L194](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/pyproject.toml#L194)).
ADR 0011 holds Cadent's download to glibc 2.39, and SteamOS 3.8 and Debian 13 are at 2.41
(the closing comment on this repository's PR #212), so the wheel sits twelve glibc releases under the floor and does not
move it. The C++ runtime it needs tops out at `GLIBCXX_3.4.22` (GCC 6).

The same libraries are also on GitHub Releases as plain tarballs
(`transcribe-native-0.6.0-<platform>.tar.gz`: shared libraries, `contract.json`, licence texts;
no headers), which is what a non-Python host would take.

## 3. Acceleration per OS

What each prebuilt binary includes, and what the user has to have:

| OS | Default wheel | The user needs | CUDA |
|---|---|---|---|
| macOS arm64 | **Metal** + CPU | nothing | n/a |
| Windows x64 | **Vulkan** + CPU | a GPU driver (it supplies `vulkan-1.dll`, the wheel's only non-system import besides the VC++ runtime) | separate 261 MB wheel |
| Linux x64 | **Vulkan** + CPU | the distro Vulkan loader, `libvulkan.so.1` | separate 258 MB wheel |

- **Degradation is designed in.** Each backend is a loadable module; without a Vulkan loader or
  driver the module "simply fails to load and CPU keeps working"
  ([E `bindings/python-native/README.md` L16](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/bindings/python-native/README.md#L16)).
  `TRANSCRIBE_BACKENDS=cpu` stops any GPU driver code from running at all
  ([E `docs/environment-variables.md` L27](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/environment-variables.md#L27)).
- **CUDA is not on PyPI.** `transcribe-cpp-native-cu12` on PyPI is a 0.0.0 name reservation; the
  real wheels exceed PyPI's size cap and are GitHub Release assets behind a PEP 503 index at
  `https://handy-computer.github.io/transcribe.cpp/whl/cu12`
  ([E `wheel-index.yml` L3](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/.github/workflows/wheel-index.yml#L3)).
- **The CUDA wheel needs cuBLAS 12 and cudart 12, and no cuDNN.** Unzipped here:
  `libggml-cuda.so` is 264 MB and its `NEEDED` entries are `libcudart.so.12`, `libcublas.so.12`,
  `libcublasLt.so.12` and the driver's `libcuda.so.1`. The wheel declares
  `nvidia-cuda-runtime-cu12` and `nvidia-cublas-cu12` and preloads them
  ([E cu12 `README.md` L25](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/bindings/python-native-cu12/README.md#L25)).
  That is the cuBLAS pair Cadent's faster-whisper pack already ships, plus one small library.
- **Two cautions on the CUDA wheel.** It carries a single CPU module the size of the default
  wheel's baseline `x64` tier (921,672 bytes) and none of the AVX2 or AVX-512 tiers, so its CPU
  fallback is presumably the slow one; that is an inference from the file list, not a
  measurement. And its preload uses `RTLD_GLOBAL`
  ([E `__init__.py` L46](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/bindings/python-native-cu12/transcribe_cpp_native_cu12/__init__.py#L46)),
  which is exactly what ADR 0010 rejected because a global cuBLAS 12 shadows cuBLAS 13's
  lookups. As a third engine beside Parakeet's CUDA 13 rung that is a conflict to design around.
- ROCm exists as a source build only (`-DTRANSCRIBE_HIP=ON`), with no prebuilt artifact.

Set against Cadent's ladder today (`cadent/stt.py`, `cadent/gpu_pack.py`, ADRs 0003 and 0010):

| | faster-whisper today | Parakeet today | transcribe.cpp |
|---|---|---|---|
| macOS | CPU | CPU | **Metal**, in the 2.8 MB wheel |
| Windows | CUDA via the 550 MB cuBLAS pack; else CPU | DirectML (any Direct3D 12 GPU); else CPU | Vulkan (any vendor), in the wheel; CUDA 12 via a 261 MB wheel + cuBLAS 12 + cudart 12 |
| Linux | CUDA via the 600 MB cuBLAS 12 pack; else CPU | CUDA 13 via the 1.3 GB pack, R580+ driver; else CPU | Vulkan (any vendor), in the wheel; CUDA 12 as on Windows |
| AMD / Intel GPUs | none | Windows only | Vulkan on Windows and Linux |

So the engine would add a GPU rung on macOS for both model families, and on Linux for AMD and
Intel, where ADR 0010 records there is none. Whether Vulkan is actually faster than Cadent's
existing rungs on a given machine is not something the sources settle (§9).

## 4. Models

### The models Cadent offers

Sizes from the catalog records ([E `catalog/`](https://github.com/handy-computer/transcribe.cpp/tree/v0.6.0/catalog));
Cadent's from `cadent/models.py`. Q8_0 is the catalog's default quantisation.

| Cadent model (size) | GGUF equivalent | Q8_0 | Q4_K_M | Licence per catalog |
|---|---|---|---|---|
| `tiny.en` (78 MB) | `handy-computer/whisper-tiny.en-gguf` | 46 MB | 44 MB | Apache-2.0 |
| `base.en` (148 MB, unlisted) | `whisper-base.en-gguf` | 85 MB | 59 MB | Apache-2.0 |
| **`distil-small.en`** (336 MB, the default) | **none** | | | |
| `small.en` (486 MB, unlisted) | `whisper-small.en-gguf` | 270 MB | 172 MB | Apache-2.0 |
| **`distil-medium.en`** (792 MB) | **none** | | | |
| `medium.en` (1.5 GB, unlisted) | `whisper-medium.en-gguf` | 831 MB | 504 MB | Apache-2.0 |
| **`distil-large-v3`** (1.5 GB) | **none** | | | |
| `large-v3` (3.1 GB, unlisted) | `whisper-large-v3-gguf` | 1.67 GB | 997 MB | Apache-2.0 |
| `parakeet-tdt-0.6b-v2` (661 MB) | `parakeet-tdt-0.6b-v2-gguf` | 730 MB | 475 MB | CC-BY-4.0 |
| `parakeet-tdt-0.6b-v3` (671 MB) | `parakeet-tdt-0.6b-v3-gguf` | 740 MB | 485 MB | CC-BY-4.0 |

- **Three of Cadent's six listed rows, including the default, have no catalog equivalent.** The
  catalog has no distil-whisper variant (`grep -ri distil catalog/ docs/models/` is empty).
- **There is a way in, unvalidated.** `transcribe_model_load_file` also accepts whisper.cpp
  `.bin` files, and its shape check is written to let "distilled / turbo variants with shrunk
  decoders (e.g. distil-medium ...)" through
  ([E `transcribe-bin-loader.cpp` L77](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/src/transcribe-bin-loader.cpp#L77)).
  **Measured here:** `distil-whisper/distil-small.en`'s own `ggml-distil-small.en.bin` (336 MB)
  loads, reports itself as `whisper-small.en`, and on `samples/jfk.wav` returns the same
  transcript faster-whisper returns for the same model, including the same dropped clause. That
  is one clip. The project publishes no WER for any distil model, and `.bin` files come in one
  precision with no Q8_0 or Q4_K_M.
- **Whisper's licence label differs from Cadent's `NOTICE`.** The catalog and the
  `openai/whisper-*` cards on Hugging Face say Apache-2.0
  ([HF API](https://huggingface.co/api/models/openai/whisper-small.en)); `NOTICE` says MIT, which
  is what `distil-whisper/*` and the turbo checkpoint declare. Worth correcting whichever engine
  ships.

### Catalog models Cadent cannot run today

All are English or include English; figures are the catalog's own (LibriSpeech test-clean WER
at Q8_0, FLEURS English WER at Q8_0).

| Model | Q8_0 | LibriSpeech / FLEURS en | Why it is interesting | Licence |
|---|---|---|---|---|
| `parakeet-unified-en-0.6b` | 731 MB | 1.60% / 3.99% | **Streams**; same size as v2 and slightly more accurate; punctuation | NVIDIA Open Model License |
| `parakeet-tdt_ctc-110m` | 135 MB | 2.43% / 6.11% | A fifth of v2's size; a candidate for the "Fastest" row `tiny.en` holds at 5.72% | CC-BY-4.0 |
| `cohere-transcribe-2.0-nano` | 528 MB | 1.59% / 4.05% | 14 languages at Parakeet v2's English accuracy | Apache-2.0 |
| `cohere-transcribe-2.0` | 2.35 GB | 1.37% / 3.27% | Most accurate listed; wants a GPU | Apache-2.0 |
| `whisper-large-v3-turbo` | 886 MB | 2.01% / 4.38% | The nearest thing to `distil-large-v3` the catalog has | MIT |
| `moonshine-streaming-medium` | 296 MB | 2.16% / 7.87% | Streams, MIT, small | MIT |
| `nemotron-speech-streaming-en-0.6b` | 730 MB | 2.31% / 6.43% | Streams, cache-aware | NVIDIA Open Model License |

Canary, Voxtral, Qwen3-ASR, Granite and the rest are multilingual or much larger, and Cadent
dictates English only (`language="en"` in `cadent/stt.py`).

### How the catalog's numbers were made, and how far they compare

- **By whom.** The engine's author, on the project's own pipeline. No third party.
- **Accuracy.** WER on the full LibriSpeech test-clean split (2,620 utterances), greedy,
  timestamps off, for every quantisation; FLEURS test at Q8_0. The current recipe runs on an
  L40S through CUDA at batch size 8
  ([E `_benchmark_profiles.json`](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/catalog/_benchmark_profiles.json)),
  but most rows for the models above are tagged `legacy-published`, with no engine commit or
  date recorded, and the Whisper page says its numbers are single Metal runs with about 0.1 point
  of run-to-run noise ([E `whisper.md` L44](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/models/whisper.md#L44)).
- **Speed.** "Compute latency (mel + encode + decode)", model load excluded, mean of three runs
  after one warm-up, on two clips (`jfk`, 11.0 s; `dots`, 35.3 s), on an Apple M4, an M4 Max and
  a Ryzen 7 PRO 4750U laptop (CPU and its integrated Radeon through Vulkan). **No discrete GPU,
  and no CUDA speed, is published.**
- **The dictation app catalog adds nothing new.** `@handy-computer/models` judges every model at
  Q8_0 on FLEURS and on the Ryzen 4750U, where "accelerated" means that laptop's integrated GPU
  through Vulkan (`benchmarks` in the package's `catalog.json`). Its `secondsPer30s` is 30
  divided by the mean realtime factor of the two clips: for Parakeet v2, 30 / 14.27 = 2.10 s on
  CPU and 30 / 27.4 = 1.09 s accelerated.

Against Cadent's benches:

| | Catalog | Cadent | Comparable? |
|---|---|---|---|
| Accuracy | LibriSpeech **test-clean**, 2,620 utterances: Parakeet v2 1.69%, `small.en` 3.09% | LibriSpeech **validation-clean**, 73 utterances: Parakeet v2 2.87%, `distil-small.en` 6.26% (`parakeet-runtime.md` §4b) | No. Different split, 36 times fewer utterances, different normalisation. Only the ordering agrees |
| Speed, clip choice | Two clips, repeated, warm | Ten clips of distinct lengths, first pass (`macos-bench-m1max.md`) | Partly. Cadent's method exists because ONNX Runtime re-plans per input length; whether ggml has an equivalent first-length cost is unmeasured |
| Speed, machine | M4, M4 Max, Ryzen 4750U | M1 Max; Ryzen AI MAX+ 395; RTX 4090 | No shared machine |

The one cross-read worth making: Cadent measured Parakeet v2 on an M1 Max CPU at 0.30 s median
over clips of 1.5 to 30 s. The catalog has the same model at 0.28 s on an M4 Max CPU and
**0.055 s on Metal** for an 11 s clip, and 0.40 s against 0.13 s on a base M4
([E `parakeet-tdt-0.6b-v2.md` L76](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/models/parakeet-tdt-0.6b-v2.md#L76)).
For Whisper the gap is the same shape: `small.en` 0.60 s CPU against 0.12 s Metal on the M4 Max.
So Metal is plausibly a 3 to 5 times gain on Apple silicon, on a number that is already under
Cadent's one-second bar for Parakeet and well over it for the larger Whisper rows.

**Measured here, CPU only, one clip.** The same 11 s clip, four threads each, six alternating
runs on the loaded box:

| | best | median |
|---|---|---|
| ONNX Runtime 1.32, Parakeet v2 int8 (Cadent's path, through `onnx-asr` 0.13) | 2.12 s | 3.37 s |
| transcribe.cpp 0.6.0, Parakeet v2 Q8_0 | 3.80 s | 4.43 s |

Identical transcripts. On this old CPU the engine's CPU path was 1.3 to 1.8 times slower than
what Cadent ships. One clip on a busy Zen 1 chip does not generalise, but it is the only
same-machine comparison in this note, and it points away from "replace Parakeet on CPU".

## 5. Features Cadent depends on

| Feature | Cadent today | transcribe.cpp |
|---|---|---|
| **Vocabulary, Whisper** | `hotwords=` into the previous-context slot, 223-token budget (`vocab-biasing.md`) | `vocabulary=[...]`, rendered as a comma-separated list into the same slot with the same 223-token budget, shared with any context prompt ([E `whisper-small.en.md` L13](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/models/whisper-small.en.md#L13)). Same mechanism, so the same weak-on-distil caveat applies |
| **Vocabulary, Parakeet** | none (`supports_hotwords = False`); post-correction only | **Phrase boosting** on the TDT and RNN-T decoders: terms become an Aho-Corasick automaton over token ids and a started match earns a logit bonus. It "changes which word is written, never whether one is", and is bit-exact with no terms ([E `prompting.md` L28](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/prompting.md#L28)). Offline only; streaming ignores it. The second-largest consumer patches this (rescoring, a default boost of 1.5 in place of 3.0), so the shipped default is not settled |
| **Token counting** | `count_tokens` under the model's tokenizer | `transcribe_tokenize` / `Model.tokenize` ([E `transcribe.h` L2522](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/include/transcribe.h#L2522)) |
| **VAD** | `vad_filter=True` (Silero inside faster-whisper); none for Parakeet | Not a flag. Silero VAD v6.2 is a separate 1.2 MB GGUF model with its own session; the caller scores the audio and slices it ([E `vad.md`](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/vad.md)). It resolves to CPU. Whisper also has a no-speech threshold in its extension struct |
| **Language** | `language="en"` | `language=` per run; an unsupported code is an error. Parakeet v3 accepts the hint but it "does not change the output" ([E `parakeet.md` L191](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/models/parakeet.md#L191)) |
| **Decoding** | beam 5 for Whisper | **Greedy only**, with Whisper's temperature fallback ([E `whisper.h` L132](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/include/transcribe/whisper.h#L132)). No `beam` appears anywhere under `src/arch/whisper/` |
| **Streaming** | none; the seam is `transcribe(audio) -> str` | `stream()` / `feed()` / `finalize()` with an append-only `committed` text and a volatile `tentative` tail ([E `transcribe.h` L2040](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/include/transcribe.h#L2040)) |
| **Input** | 16 kHz float32 | 16 kHz mono float32; no resampler |

**Streaming, per family.** Whisper: no ("chunked 30-second windows only",
[E `whisper.md` L106](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/models/whisper.md#L106)).
Parakeet: only `parakeet-unified-en-0.6b` and its multilingual sibling, as buffered streaming
with 160 ms to 2.08 s of lookahead; "other Parakeet variants run offline only"
([E `parakeet.md` L178](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/models/parakeet.md#L178)).
The cache-aware Nemotron models, Moonshine Streaming and Voxtral Realtime stream natively. So
streaming is a new model as well as a new seam, and it gives up vocabulary boosting.

**Measured here.** With the PyPI wheel on CPU: Silero VAD segmented the clip;
`moonshine-streaming-tiny` streamed it in 0.5 s chunks, `committed` growing monotonically to the
correct sentence; Parakeet v2 reported `supports("vocabulary") == True` and accepted terms.
Whether boosting actually rescues a misheard term was not tested. One second of silence returned
`''` from Parakeet and `'you'` from `whisper-tiny.en`, so the Whisper path still needs a gate in
front of it, as it does today.

## 6. Packaging

**Into the PyInstaller build.** Mechanically it is the `llama_cpp` hook again
(`packaging/hooks/hook-llama_cpp.py`), with two additions:

1. `collect_dynamic_libs("transcribe_cpp_native")`. Nothing links these libraries; the binding
   `ctypes.CDLL`s one and the engine then `dlopen`s every backend module it finds in that
   directory, so PyInstaller's analysis sees none of them.
2. `copy_metadata("transcribe-cpp-native")`. The binding finds its native library through the
   `transcribe_cpp.native` entry point, which a freeze drops. The alternative is to set
   `TRANSCRIBE_LIBRARY` to the bundled path before import. The engine's repository mentions
   PyInstaller nowhere, so this is untested by upstream.

On Windows the DLLs import `MSVCP140.dll` and `VCRUNTIME140*.dll`; the freeze has to carry
both, and whether it already does for its other native code was not checked. On macOS the five dylibs need signing with the rest, which
PyInstaller does as it places them.

**Download size.**

| | Added as a third engine | Removed if it replaced Parakeet's runtime | Removed if it replaced faster-whisper |
|---|---|---|---|
| macOS | +9.5 MB unpacked (2.8 MB wheel) | `onnxruntime`, `onnx_asr` | `ctranslate2`, `av`, `tokenizers`, `faster_whisper` |
| Windows | +55 MB unpacked (18.3 MB wheel) | DirectML `onnxruntime`: 66 MB unpacked, 16 MB compressed (`parakeet-runtime.md` §3) | as above |
| Linux | +65 MB unpacked (22.9 MB wheel) | `onnxruntime-gpu`: **335 MB installed** (measured in the existing venv) | `ctranslate2` 92 MB, `av` 107 MB, `tokenizers` 12 MB (measured, scratch venv) |

For scale, the v0.7.0 release assets are a 106 MiB Windows installer and a 114 MiB macOS DMG
(`gh release view v0.7.0`). faster-whisper cannot simply be dropped while Silero VAD comes from
it, but the engine brings its own. Whether `av` is in Cadent's frozen bundle today was not
checked; the build decides that, not the venv.

**One process with `llama-cpp-python`, or a subprocess?** Both carry their own ggml.

- **Linux x64: measured here, they coexist.** `llama-cpp-python` 0.3.38 (Vulkan wheel) and
  `transcribe-cpp` 0.6.0 each loaded a model and ran, in both orders and interleaved, on CPU,
  in one process. The two ggml copies have different sonames (`libggml.so.1` against
  `libggml.so`), both sets were mapped, and an `LD_DEBUG=bindings` trace showed no ggml symbol
  bound across the two (2,829 of the engine's bindings went to its own copy; the only crossings
  were C++ runtime weak symbols). This held even though `llama_cpp` loads its libraries
  `RTLD_GLOBAL`. Not tested: both on Vulkan at once.
- **Windows: unproven, and the names collide.** Both wheels ship `ggml.dll`, `ggml-base.dll` and
  `ggml-vulkan.dll` (different builds: 712,192 against 705,536 bytes for `ggml-base.dll`), and
  `transcribe.dll` imports `ggml.dll` and `ggml-base.dll` by bare name. Windows can resolve
  an import to a DLL "with the same module name" that "is already loaded into memory (no matter
  which folder it was loaded from)"
  ([DLL search order](https://learn.microsoft.com/en-us/windows/win32/dlls/dynamic-link-library-search-order)).
  Whichever library loads second may therefore be handed the other's ggml. This needs a real
  test (§9), and until it passes the safe assumption is a subprocess on Windows.
- **macOS: not measured.** Cadent builds `llama-cpp-python` from source there, so the answer
  depends on that build.
- **What others do.** The largest dictation app on this engine runs it in a child process, for
  crash isolation rather than for ggml: "A GPU driver fault, `GGML_ASSERT` abort, or hang then
  kills only the worker", with a retry in a CPU-only worker. The coding-agent app does the same
  and notes that teardown during in-flight inference segfaults, so it kills the worker instead.
  Projects that statically link two ggml copies report the linker rejecting or silently merging
  them (`native-host-language.md` §3).

A worker process therefore answers the Windows question and the crash question together, and it
fits how Cadent already loads speech: off the GUI thread, one transcription at a time. The
binding enforces one compute call at a time per model in any case
([E `docs/bindings.md` L101](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/bindings.md#L101)).

**Licence obligations.**

- **Software.** MIT four times over: transcribe.cpp, ggml, miniz, Silero VAD. Each asks for its
  copyright notice in copies. The wheel carries the four texts under `dist-info/licenses/`, which
  a freeze does not copy, so they have to be collected deliberately. Cadent's `NOTICE` covers
  model licences only today.
- **Models.** Parakeet stays CC-BY-4.0 with NVIDIA attribution; the publisher line changes from
  `istupakov`'s ONNX exports to `handy-computer`'s GGUF conversions. Each new model brings its
  own terms, and the two most interesting streaming models are under the NVIDIA Open Model
  License, which nobody has read for Cadent yet.

## 7. Fit

**Behind the seam.** `SttEngine` in `cadent/stt.py` is `transcribe(audio, sample_rate,
hotwords) -> str`, `count_tokens`, `supports_hotwords` and a `device`, and the glossary derives
the engine from the model. A third engine fits without bending any of that:

- A third entry in `ENGINES`, and rows in `SPEECH_MODELS` with `engine="transcribe-cpp"`. Model
  ids are unique across engines, so the GGUF rows need their own ids (Cadent's `tiny.en` and a
  GGUF `whisper-tiny.en` are different files).
- `hotwords: str` maps to `vocabulary: list[str]`, and `supports_hotwords` becomes true for
  Parakeet on this engine. That is new behaviour: the Settings copy that says Parakeet cannot be
  biased would be wrong for these rows.
- `stt_runtimes` gains the engine's rungs per platform (`auto`, `cpu`, plus `metal`, `vulkan`
  or `cuda`). The landed rung can be read back from `model.backend` and `model.device`, which is
  what the rule in `linux-gpu-runtimes.md` wants: landed rungs are "read off the runtime and
  never inferred".
- **The real-encode rule still applies and is not answered by the sources.** Cadent commits to
  a device only after a real encode (`cadent/stt.py`). The engine documents that a failed GPU *initialisation* falls back to
  CPU; nothing documents what a GPU that initialises and then fails at first inference does,
  and the apps that ship it treat that case as a process death. The probe would be a real
  `run()` on a short buffer, as now.
- Downloads are single files (`hf_hub_download` of one `.gguf`), simpler than either current
  engine's pattern lists.
- **Streaming does not fit the seam.** It needs a second method, a session that lives across
  the hold, and an injection path that types `committed` text as it arrives. That is a feature
  with its own design, not part of adopting the engine.

**What a replacement would let Cadent drop.**

| If it replaced | Dropped | Kept or gained | Blocked by |
|---|---|---|---|
| **Parakeet's ONNX Runtime path** | `onnx-asr`; `onnxruntime-directml` and `onnxruntime-gpu` and the `[tool.uv] override-dependencies` that arbitrates them; the Parakeet **CUDA 13 pack edition** (1.3 GB) and its R580 driver floor; the `dx12_gpu_present` probe; probe-then-discard and its ~11 s load; the DirectML per-length plan cost | Vulkan on every vendor; Metal; phrase boosting | CPU speed (§4): most machines without a usable GPU would run it on CPU, where the one comparison here has it behind. Silero VAD currently arrives through faster-whisper's `onnxruntime` requirement, so `onnxruntime` only leaves when faster-whisper does too |
| **faster-whisper** | `ctranslate2`, `av`, `tokenizers`; the cuBLAS pack on Windows unless CUDA is kept | Metal and Vulkan for Whisper | No distil GGUFs, so the default model and two more rows have no validated equivalent; no beam search |
| **Both** | every row above, plus the whole GPU support pack if Vulkan is judged enough (otherwise one edition, cuBLAS 12 + cudart 12, for both families) | One runtime, one ggml lineage shared in kind with cleanup | Both blockers, and a single-maintainer pre-1.0 dependency under the entire speech path |

## 8. Measured here: the commands

All on q (see the top of this note), in a scratch `uv` environment on Python 3.12, outside the
repository.

```sh
uv venv --python 3.12 venv
uv pip install --python venv/bin/python transcribe-cpp numpy huggingface_hub \
    "onnx-asr>=0.13" onnxruntime faster-whisper
uv pip install --python venv/bin/python llama-cpp-python --only-binary llama-cpp-python \
    --extra-index-url https://abetlen.github.io/llama-cpp-python/whl/vulkan \
    --index-strategy unsafe-best-match
```

Resolved: `transcribe-cpp` and `transcribe-cpp-native` 0.6.0, `onnxruntime` 1.32.0, `onnx-asr`
0.13.0, `llama-cpp-python` 0.3.38. Audio was `samples/jfk.wav` from the engine repository
(11.0 s, 16 kHz mono), read with `wave` into float32. Models, by `hf_hub_download`:
`handy-computer/whisper-tiny.en-gguf` and `parakeet-tdt-0.6b-v2-gguf` (Q8_0),
`silero-vad-v6.2-gguf` (F32), `moonshine-streaming-tiny-gguf` (Q8_0),
`istupakov/parakeet-tdt-0.6b-v2-onnx` (Cadent's four patterns),
`distil-whisper/distil-small.en` (`ggml-distil-small.en.bin`), and
`ggml-org/models` (`tinyllamas/stories15M-q4_0.gguf`) as a stand-in LLM.

**glibc floor and dependencies** (§2, §3), on the unzipped wheels:

```sh
for f in transcribe_cpp_native/_native/*.so; do objdump -T "$f"; done \
    | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1          # GLIBC_2.27
readelf -d transcribe_cpp_native/_native/libggml-vulkan.so | grep NEEDED
readelf -d transcribe_cpp_native_cu12/_native/libggml-cuda.so | grep NEEDED
objdump -p transcribe_cpp_native/_native/transcribe.dll | grep 'DLL Name'
```

**It loads and transcribes** (§2). `transcribe_cpp.backends()` listed the CPU and the box's
Quadro P400 through Vulkan; every run below forced `backend="cpu"`.

```python
import transcribe_cpp as t
with t.Model("parakeet-tdt-0.6b-v2-Q8_0.gguf", backend="cpu") as m, m.session(n_threads=4) as s:
    print(m.backend, m.supports("vocabulary"), m.capabilities.supports_streaming)
    print(s.run(pcm, language="en").text)
    print(repr(s.run(np.zeros(16000, np.float32)).text))
```

**`pair.py`, the CPU comparison** (§4): both models loaded in one process, one warm-up each,
then six alternating timed runs.

```python
so = ort.SessionOptions(); so.intra_op_num_threads = 4
o = onnx_asr.load_model("nemo-parakeet-tdt-0.6b-v2", path=onnx_dir, quantization="int8",
                        providers=["CPUExecutionProvider"], sess_options=so)
s = t.Model(gguf, backend="cpu").session(n_threads=4)
for _ in range(6):
    time(lambda: o.recognize(pcm, sample_rate=16000)); time(lambda: s.run(pcm))
```

**Features** (§5):

```python
with t.Model("silero-vad-v6.2-F32.gguf") as vm, vm.vad_session() as vad:
    vad.run(padded_pcm).segments
with t.Model("moonshine-streaming-tiny-Q8_0.gguf", backend="cpu") as m, \
        m.session(n_threads=4) as s, s.stream() as st:
    for i in range(0, len(pcm), 8000):
        st.feed(pcm[i:i + 8000]); st.text().committed; st.text().tentative
    st.finalize(); st.snapshot().text
s.run(pcm, vocabulary=["Kubernetes"])                         # Parakeet v2, accepted
t.Model("ggml-distil-small.en.bin", backend="cpu")            # loads; variant "whisper-small.en"
WhisperModel("distil-small.en", device="cpu", compute_type="int8").transcribe(
    pcm, language="en", beam_size=5, vad_filter=True)         # same transcript, beam 5 and beam 1
```

**`coexist.py`, one process with `llama-cpp-python`** (§6): run with the order `la`, `al`,
`lal` and `ala`, then again under `LD_DEBUG=bindings`.

```python
def asr():
    import transcribe_cpp as t
    with t.Model(gguf_asr, backend="cpu") as m, m.session(n_threads=4) as s:
        return s.run(pcm).text
def llm():
    from llama_cpp import Llama
    l = Llama(model_path=gguf_llm, n_ctx=256, n_gpu_layers=0, n_threads=4, verbose=False)
    return l("Once upon a time", max_tokens=12, temperature=0)["choices"][0]["text"]
for step in order: print(step, {"a": asr, "l": llm}[step]())
print(sorted({l.split()[-1] for l in open("/proc/self/maps") if "ggml" in l}))
```

```sh
LD_DEBUG=bindings LD_DEBUG_OUTPUT=out python coexist.py la ...
grep -cE 'binding file .*transcribe_cpp_native/_native/[^ ]+ \[0\] to .*llama_cpp/lib/' out.*
```

The count was 1 for order `la` (a `std::_Sp_make_shared_tag` weak symbol) and 0 for `al`; in the
other direction 0 and 2.

## 9. Recommendation, and what only a measurement can answer

**Recommendation.** Adopt it as a **third engine**, starting with a macOS-only prototype that
offers Parakeet v2 and one Whisper row on Metal. That is the cheapest place to learn the most:
the wheel is 2.8 MB, there is no pack and no driver, Cadent has no GPU speech rung there to
regress, and the Metal build of llama.cpp is already in the process to test coexistence
against. Decide on replacement only after the Windows and Linux numbers exist. The evidence it
rests on: §2 (an official Python binding and a glibc floor far under ADR 0011's), §3 (Metal in
the default wheel), §4 (the project's Metal figures, and the CPU result against it), §5 (greedy
only, and no streaming for Cadent's models), §6 (Linux coexistence measured, Windows not).

For the host language: **stay on Python** for this. The binding is the same C ABI the Rust and
Swift bindings wrap, so nothing about the engine's GPU or streaming paths is out of Python's
reach. The reasoning is in `native-host-language.md`.

**Already settled; a prototype need not re-ask.** The Python route and its glibc floor; what
each wheel contains; that CUDA needs cuBLAS 12 and cudart 12 and no cuDNN; which Cadent models
have GGUFs; that vocabulary, VAD, tokenisation and streaming are reachable from Python; that the
two ggml copies coexist in one Linux process on CPU.

**Open, each with its machine and smallest experiment.**

| # | Question | Machine | Smallest experiment |
|---|---|---|---|
| 1 | Is Metal faster than Cadent's CPU rungs on Cadent's own clips, and by how much? | `agentx` | `scripts/bench_cpu_stt.py --make-set`, then time Parakeet v2 Q8_0 and `small.en` Q8_0 on `backend="metal"` and `"cpu"` over the same ten clips, beside the script's existing ONNX Runtime and faster-whisper rows. Report median, p95 and load time. Before the engine exists behind the seam this is §8's `pair.py` with a clip loop |
| 2 | Does ggml pay a first-run or first-length cost on Metal, the way DirectML does? | `agentx` | In the same run, time the first transcription after load separately, and compare ten distinct lengths against one clip repeated ten times |
| 3 | Do the engine's Metal and llama.cpp's Metal share a process? | `agentx` | Load the cleanup model as `Cleaner` does, then transcribe on Metal, in both orders, and run each twice. Pass is correct output and no abort |
| 4 | Does the engine share a **Windows** process with `llama-cpp-python`? | `beast` if it runs Windows; otherwise any Windows box | The 30-line script in §8 (`coexist.py`), both orders. Then inspect which `ggml-base.dll` each of `transcribe.dll` and `llama.dll` resolved (Process Explorer, or `ctypes.windll.kernel32.GetModuleFileNameW` over the loaded modules). A crash or a shared module settles it for a subprocess |
| 5 | CUDA and Vulkan against Cadent's rungs on a discrete GPU | `beast` | Parakeet v2: engine on `cuda` and on `vulkan` against ONNX Runtime CUDA and DirectML. `small.en`: engine on `cuda` against faster-whisper `small.en` on CUDA. Eight clips of distinct lengths, as `parakeet-runtime.md` §4b. No one has published a discrete-GPU number for this engine |
| 6 | Is the CPU path really slower than ONNX Runtime, or was that q? | Any idle x86 box; `beast` with `backend="cpu"` will do | Re-run §8's `pair.py` idle, at 4 and 8 threads, with Q8_0 and Q4_K_M, on three clip lengths. `linux-parakeet-cpu-bench.md` §2 is the ONNX Runtime side of the same question |
| 7 | What does a GPU that initialises and then fails at first inference do: raise, fall back, or abort? | `beast` | Force the failure (`TRANSCRIBE_TEST_DEV_INIT_THROW` covers init only; for inference, request Vulkan with the model larger than free VRAM) and observe. Decides whether Cadent's probe can live in-process |
| 8 | Does Parakeet phrase boosting rescue real misrecognitions? | q is enough (CPU, correctness only) | The vocabulary set `vocab-biasing.md` planned for hotwords: a list of terms, clips that speak them, recall with and without `vocabulary=` |
| 9 | Are distil-whisper `.bin` files as accurate here as on CTranslate2, greedy against beam 5? | q is enough, slowly; any box | `scripts/bench_parakeet.py --wer` over the same 73 utterances: faster-whisper `distil-small.en` at beam 5 against the `.bin` on this engine |
| 10 | Does the frozen app find and load the library? | Any build machine, one per OS | Add the hook from §6 to a scratch branch, build, and run `scripts/smoke_frozen.py` extended to load one GGUF |
