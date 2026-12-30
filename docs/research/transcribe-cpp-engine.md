# transcribe.cpp as a speech engine (research, 2026-12-28)

The question: should Cadent adopt `transcribe.cpp`, the C++/GGUF speech engine published by
the `handy-computer` organisation, and if so as a third engine beside `faster-whisper` and
`parakeet` or as a replacement for one or both. It came up because a coding-agent desktop app
ships local dictation on it (npm `transcribe-cpp` 0.6.0 plus the catalog package
`@handy-computer/models` 0.5.0), and the untested hunch was that it could give Cadent GPU
speech on macOS and streaming transcription.

**The premise the answer is judged on.** A lean application first: memory while idle and with
a model loaded, CPU while idle, download and installed size, time from launch to ready. The
companion note, [`native-host-language.md`](native-host-language.md), takes the baseline and
asks which language and UI a lean Cadent would have; this note is about the engine.

**Stack context.** Cadent 0.7.0 at `a78c197`: faster-whisper on CTranslate2 and Parakeet
through `onnx-asr` on ONNX Runtime (DirectML on Windows, a CUDA 13 pack on Linux, CPU on macOS),
cleanup on `llama-cpp-python` (the Vulkan wheel on Windows and Linux, a Metal source build on
macOS), frozen with PyInstaller. The engine was read at tag
[`v0.6.0`](https://github.com/handy-computer/transcribe.cpp/tree/v0.6.0) (`fcdf11ce`,
2026-12-07); links below marked **E** are paths under that tag. Wheel contents were inspected by
downloading and unzipping the artifacts, as `linux-gpu-runtimes.md` did.

**What was measured, and where.** Four machines.

- **q**: AMD Ryzen Embedded V1500B (Zen 1, 4 cores / 8 threads), 31 GB, Arch Linux, glibc 2.44,
  CPU only, and no VNNI instructions. Everything in §8. Its first timings were taken at a load
  average of 8 to 18; the CPU rows were taken again on 2026-12-29 with the box near idle, and
  those are the ones quoted. Its memory figures stand from both.
- **beast**: Intel i9-13900KS, RTX 4090, Windows 11, in ordinary use and not idle. Measured
  twice: on 2026-12-28, and again on 2026-12-29 with Windows' throttling of background
  processes switched off and left on for every row (§4). Recorded in
  `transcribe-cpp-bench-beast.md` (PRs #245 and #248), cited below as **[B]**. Where the two
  runs differ, both are given and named.
- **minibeast**: AMD Ryzen AI Max+ PRO 395 with its integrated Radeon 8060S, Windows 11, in use
  during the runs (a game and a remote-desktop session open). Measured twice: on 2026-12-28,
  and on 2026-12-29 with throttling controlled. Recorded in `transcribe-cpp-bench-minibeast.md`
  (PRs #243 and #248), cited as **[M]**.
- **agentx**: Apple M1 Max, 32 GB, macOS, on mains power. Recorded in
  `transcribe-cpp-bench-agentx.md` (PR #246), cited as **[A]**.

The three follow-up benches were run to check q's speed numbers and to answer the questions
this note first left open; their commands are in those notes. A fourth note,
`pure-rust-speech-engines.md` (PR #248), cited as **[R]**, surveyed and benched engines with no
C or C++ in them, on beast. The one that mattered, `wavo`, was then run on agentx and
minibeast beside this engine in the same sessions ([A], [M]) and on q here; §7 has the result.
Nothing has been measured on
Vulkan under Linux, on an Intel or a discrete AMD GPU, or on any Apple chip but that one.

**Naming.** Libraries, packages and model publishers are named and linked. Other dictation
apps are described, not named, following the convention `vocab-biasing.md` records.

## Verdict

**Make it Cadent's speech runtime, on Vulkan and Metal, with an all-Parakeet English ladder,
in place of the two Cadent has. A third engine beside them would make Cadent heavier; replacing
them is the largest single thing that makes it lighter, in any language.** The three follow-up
benches turned nearly every gate this recommendation waited on. A pure-Rust engine that reads
the same model files has since been measured faster on one machine; it does not displace this
one yet (last bullet, and §7).

- **Accuracy holds.** On Cadent's 73 utterances Parakeet v2 at Q8_0 scores 2.78%, the same as
  ONNX Runtime; Q4_K_M 2.96 to 3.04%; the 110M Parakeet 4.35%; today's default
  `distil-small.en` 6.26%. Vulkan and Metal score within one error of the CPU (§4).
- **GPU on Windows.** Through Vulkan it is 5 to 10 times faster than ONNX Runtime on DirectML
  on both GPUs measured (0.06 s against 0.46 s per dictation on the RTX 4090, and against 0.94
  s when Windows throttles the process), and it beat its own CUDA build. So no CUDA wheel and
  no GPU support pack (§3).
- **GPU on macOS.** On an M1 Max, Metal runs Parakeet v2 in 0.13 s over Cadent's clips against
  0.29 s for today's Parakeet and 0.87 s for today's default. That is real and smaller than the
  project's M4 Max figures suggested, which this chip takes twice as long to match. It replaces
  ADR 0003's CPU-only rung (§3, §7).
- **Memory.** For the same Parakeet v2 the engine's process holds a third of ONNX Runtime's
  private memory or less on all four machines. On a Mac the process shows 161 MiB against
  1,401, and Metal holds about 0.6 GiB more for the GPU while in use, which it gives back after
  a few idle minutes (§4).
- **Size.** The runtimes it replaces are 48% of the macOS app and 47% of the Windows one: 204
  MiB installed and about 50 MiB of the 107 MiB Windows installer, against about 53 MiB
  installed for the engine (§6).
- **Load.** Under a second from a cold file on every backend measured, and 0.15 s on Metal,
  against 4.6 to 7.8 s for DirectML. Each GPU backend compiles shaders once, for 3 to 5 s (§3).
- **What it costs: Parakeet v2 on a CPU.** At equal thread counts the engine takes 1.4 to 3.7
  times as long as ONNX Runtime on three modern CPUs: 2.0 to 2.6 times on beast and 1.7 to 3.7
  on minibeast once Windows' throttling was taken out of the comparison. So it was not q's load. In absolute
  terms that is 0.3 to 0.6 s for an 11 s dictation there, and the 110M model is faster than
  ONNX Runtime's v2. On an old 4-core CPU v2 takes 2.3 to 3 s, and the 110M model, at 0.6 to
  0.7 s, is the default (§4, §7).
- **Windows throttles background processes, and today's runtimes with them.** On beast, ONNX
  Runtime and faster-whisper ran 2 to 7 times slower once Windows had moved them to the
  efficiency cores, and 1.2 to 1.9 times slower on minibeast, which has none. The engine's
  threads opt out, so it did not slow down on either. Whether Windows treats Cadent itself
  that way is not established (§4).
- **Whisper loses its place, but not for the reason first given.** q's "twice as slow" shrank
  on modern CPUs to level on two of them and 1.2 to 1.5 times on beast. The 110M Parakeet
  beats both Whisper models on accuracy, speed, size and memory, so the English ladder needs no
  Whisper row (§7).
- **A worker process.** The engine cannot share a Windows process with `llama-cpp-python`. On
  macOS and Linux it can, but on a Mac a process that exits with a Metal model still open
  aborts, which is one more reason to keep the model in a process of its own (§6).
- **Streaming** exists in the engine but not for any model Cadent offers today (§5).
- **The risk** is a pre-1.0 engine with one maintainer under the whole speech path (§1).
- **A pure-Rust engine, `wavo`, was measured on all four machines and is not taken up.** At
  equal accuracy it wins clearly in two places: an x86 CPU with VNNI (2 to 4 times faster than
  this engine) and beast's RTX 4090 (1.6 times, which is 0.03 s). It loses on the Radeon
  through Vulkan (1.3 to 2 times slower), is level on Metal while holding five times the
  memory and never releasing it, and elsewhere on a CPU leads by 1.1 to 1.4 times with ONNX
  Runtime ahead of both. It holds about twice this engine's private memory on every CPU and
  cannot load either file of the ladder. The seam stays engine-neutral, which is free; `wavo`
  is not shipped and not carried in the prototype (§7).

Separately, and whatever happens here: the Parakeet ONNX files Cadent downloads were replaced
upstream on 2026-12-16 and the new ones fail on DirectML, so a new download of Parakeet on
Windows already runs on the CPU. Installs that have the earlier files keep them and keep
DirectML (§4).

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
The survey is in `native-host-language.md` §4.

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
| Node, Rust, Swift | Official bindings ([E `README.md` L229](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/README.md#L229)) | See `native-host-language.md` §2 |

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
- **Two cautions on the CUDA wheel.** It carries a single baseline CPU module and none of the
  AVX2 or AVX-512 tiers; on beast its CPU path ran about 8 times slower than the default wheel's
  ([B]). And its preload uses `RTLD_GLOBAL`
  ([E `__init__.py` L46](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/bindings/python-native-cu12/transcribe_cpp_native_cu12/__init__.py#L46)),
  which is exactly what ADR 0010 rejected because a global cuBLAS 12 shadows cuBLAS 13's
  lookups.

- ROCm exists as a source build only (`-DTRANSCRIBE_HIP=ON`), with no prebuilt artifact.

Set against Cadent's ladder today (`cadent/stt.py`, `cadent/gpu_pack.py`, ADRs 0003 and 0010):

| | faster-whisper today | Parakeet today | transcribe.cpp |
|---|---|---|---|
| macOS | CPU | CPU | **Metal**, in the 2.8 MB wheel |
| Windows | CUDA via the 550 MB cuBLAS pack; else CPU | DirectML (any Direct3D 12 GPU); else CPU | Vulkan (any vendor), in the wheel; CUDA 12 via a 261 MB wheel + cuBLAS 12 + cudart 12 |
| Linux | CUDA via the 600 MB cuBLAS 12 pack; else CPU | CUDA 13 via the 1.3 GB pack, R580+ driver; else CPU | Vulkan (any vendor), in the wheel; CUDA 12 as on Windows |
| AMD / Intel GPUs | none | Windows only | Vulkan on Windows and Linux |

### Measured on Windows

One dictation, seconds, median over clips of distinct lengths, Parakeet v2 unless marked. beast
was measured twice; its re-run ran every row with Windows' throttling of the process off and
again as Windows left it (§4), two processes per cell:

| | beast: RTX 4090, first run [B] | beast re-run, throttling off | beast re-run, as is | minibeast: Radeon 8060S, integrated [M] |
|---|---|---|---|---|
| Clips | eight, 1.4 to 33.7 s | the same | the same | eight of 3.0 to 5.9 s; eight of 3.5 to 56.9 s |
| engine, **Vulkan**, Q8_0 | **0.055** | 0.056 to 0.060 | 0.055 to 0.069 | **0.044**; 0.117 |
| engine, Vulkan, Q4_K_M | 0.054 | 0.056 to 0.059 | 0.056 to 0.057 | 0.043; 0.117 |
| engine, Vulkan, 110M Parakeet | 0.035 | 0.036 to 0.037 | 0.036 to 0.037 | 0.026; 0.066 |
| engine, CUDA, Q8_0 | 0.083 | 0.087 to 0.088 | 0.087 to 0.090 | n/a |
| ONNX Runtime, **DirectML**, int8 (the files installed before 2026-12-16) | 0.524 | 0.452 to 0.470 | **0.925 to 0.950** | 0.433; 0.627 |
| ONNX Runtime, CUDA, int8 | 0.692 | 0.81 to 0.96 | **2.9 to 3.0** | n/a |
| faster-whisper, CUDA, `distil-small.en` | 0.073 | 0.073 to 0.074 | 0.076 to 0.136 | n/a |
| Load plus a first short run, cold file: engine Vulkan / engine CPU | 0.58 / 0.36 | 0.60 / 0.39 | 0.59 / 0.40 | 0.74 / 0.56 |
| The same for ONNX Runtime on DirectML (one session; Cadent builds two) | 4.66 | 4.67 | **6.61** | 7.57 (both sessions) |
| GPU memory, engine Vulkan Q8_0 / engine CUDA / DirectML | 734 / 1,106 / 1,448 MiB | within 12 MiB of the first run | | not read |

- **Vulkan is 5 to 10 times faster than DirectML on both GPUs**, for the same model at the same
  accuracy, and uses half the GPU memory. On beast the factor was 9.5 in the first run, 8 in
  the re-run with throttling off and about 15 as is. On minibeast it was 5 to 10, with the
  process's throttling not controlled.
- **The engine's GPU rows did not move between runs or with throttling. Today's GPU rungs
  did.** DirectML doubled, from 0.46 to 0.94 s, and ONNX Runtime's CUDA path tripled, when
  Windows throttled the process, although the model is on the GPU; they lean on the CPU.

- **Vulkan beat the engine's own CUDA build** on the 4090, by 1.5 times, with less memory and no
  second wheel. Nothing measured argues for the 258 MB CUDA wheel, its cuBLAS and cudart, or a
  GPU support pack to carry them.
- **No per-length cost.** Distinct lengths and repeated ones take the same time on Vulkan.
  DirectML's cost is real and is not only about new lengths: on minibeast a session first run
  on one length stayed two to five times slower on another, however often it repeated ([M]).
- **Vulkan pays once for its shaders.** The first run ever took 4.2 s on beast and
  2.7 s on minibeast, with a few more slow clips in that first process; the next process ran at
  full speed from the driver's cache. "Once per machine" is not established: every repeat here
  was the same Python program, and on minibeast a second program running `wavo`'s shaders paid
  again after the first had built them ([M]). A frozen Cadent should expect to pay once itself. The cache survived a restart of beast: the first Vulkan
  clip after it took 0.051 s. Cadent already spends a load-time warm-up on exactly this for
  llama.cpp's Vulkan (`llama-runtime.md` §6), and the same is needed here. Whether a driver
  update clears the cache was not tested.
- **A model loads in well under a second.** That is fast enough to drop an idle model and
  reload it while the user is still speaking. Both machines have fast NVMe disks.
- **DirectML is not a loss.** On minibeast it was slower than the same machine's CPU on short
  clips (0.42 s against 0.16 s), and it does not run the current ONNX files at all (§4).
- **A GPU that cannot allocate raises.** With the device's buffer size capped, a model too big
  to load raised `OutOfMemory` at load, and one that loaded but could not run a long clip raised
  it from `run()`; the same session then transcribed a short clip correctly. `backend="auto"`
  falls back to the CPU only when device initialisation fails. A lost device or a driver reset
  was not provoked ([B]).

### Measured on macOS

An M1 Max, Cadent's ten clips of 0.7 to 49.8 s, each runtime at the thread count it picks for
itself, median of three rounds ([A]):

| Runtime, model | median over the clips | p95 | a 10.2 s clip |
|---|---|---|---|
| engine, **Metal**, v2 Q4_K_M | **0.129** | 0.390 | 0.103 |
| engine, Metal, v2 Q8_0 | 0.124 | 0.378 | |
| engine, Metal, 110M Parakeet | 0.055 | 0.164 | 0.045 |
| ONNX Runtime, CPU, v2 int8, as Cadent calls it | **0.285** | 1.034 | 0.222 |
| the same at 8 threads, its best here | 0.211 | 0.729 | 0.167 |
| faster-whisper, CPU, `distil-small.en`, as Cadent calls it | **0.865** | 4.863 | 0.784 |
| engine, CPU, v2 Q8_0 | 0.350 | 1.206 | |
| engine, CPU, v2 Q4_K_M | 0.480 | 1.611 | |
| engine, CPU, 110M Parakeet | 0.097 | 0.344 | 0.075 |

- **Metal is 2.2 times faster than today's Parakeet and 6.7 times faster than today's
  default.** Against ONNX Runtime at its best thread count it is 1.6 times. On a dictation of
  8 to 10 s that saves 0.1 s against Parakeet and 0.6 to 0.7 s against `distil-small.en`. The
  gain grows with length and is nothing on a clip under a second.
- **It is about half of what the project's figures promise.** The same harness and clips the
  project publishes for an M4 Max give 0.102 s here against its 0.055 s for v2 on Metal, while
  the CPU figures match (0.280 against 0.278 s). Metal is 2.7 to 3.7 times the engine's own CPU
  path on this chip, not 5.
- **It frees the CPU.** The Metal rows use 1.5 to 1.8 cores for that shorter time; ONNX Runtime
  uses 5.
- **No per-length cost.** New lengths and repeated ones take the same time. The first run after
  a load costs 0.02 s more, and a GPU left idle for a few seconds is slower for one clip (0.094
  s back to back, 0.12 to 0.14 s after 8 s idle), which is how a dictation usually finds it.
- **Shaders are compiled once per app, for about 5 s, when the library starts.** Initialising
  Metal compiles 37 shader libraries, and the Python binding does that inside
  `import transcribe_cpp`, before any model is named. A later process imports in 0.09 s. The
  cache follows the app: Python inside a throwaway `.app` paid again, and so did a new path to
  the executable; replacing that app in place, with the same binary, did not. An update that
  ships a different binary or signature, an engine upgrade and a macOS update were not tested.
- **A model loads in 0.15 s.** From a cold file, v2 at Q4_K_M loads and runs a clip in 0.15 s on
  Metal, Q8_0 in 0.19 s, the 110M model in 0.07 s. One ONNX Runtime session takes 0.56 s.
- **The GPU's memory does not show in the process** (§4).

So the engine gives Windows and macOS a GPU rung that is faster than anything Cadent has there
now: by ten times on Windows, and by two on a Mac, where today's Parakeet is already quick.
What is unmeasured is Vulkan under Linux (where ADR 0010 records no GPU rung at all for AMD and
Intel), an Intel GPU, an older or small NVIDIA card, a discrete AMD card, and a smaller Mac.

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
| `granite-speech-5.0-470m-turboctc` | 506 MB (279 MB at Q4_K_M) | 1.33% / 4.61% | On Cadent's own set a pure-Rust engine scored it 1.91%, against 2.78% for Parakeet v2 ([R]). The catalog's two sets disagree on whether it beats v2. A model to measure, on this engine first (§7) | Apache-2.0 |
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

The published figures can now be checked against one of Cadent's machines. On an M1 Max the
engine's CPU times match the project's M4 Max ones (0.280 against 0.278 s for v2 at Q8_0 on its
`jfk` clip), and its Metal times are about twice as long (0.102 against 0.055 s) ([A]). So the
catalog's speeds are sound for the chip they name, and on a GPU they do not carry down to an
older one. The same run agrees with Cadent's August bench: 0.29 s for Parakeet v2 on ONNX
Runtime and 0.87 s for `distil-small.en`, against 0.30 and 0.78 s then on a shorter clip set.

### Measured: memory

One process per runtime on q, after four transcriptions of an 11 s clip (each figure includes
about 30 MiB of Python and numpy):

| Runtime and model | RSS | anonymous (`Pss_Anon`) | file-backed (`Pss_File`) |
|---|---|---|---|
| ONNX Runtime, Parakeet v2 int8 (today's recommended) | 1,172 MiB | **1,130 MiB** | 31 MiB |
| faster-whisper, `distil-small.en` int8 (today's default) | 420 MiB | 348 MiB | 60 MiB |
| transcribe.cpp, Parakeet v2 Q8_0 | 1,168 MiB | **393 MiB** | 762 MiB |
| transcribe.cpp, Parakeet v2 Q4_K_M | 913 MiB | 404 MiB | 496 MiB |
| transcribe.cpp, `parakeet-tdt_ctc-110m` Q8_0 | 385 MiB | 168 MiB | 205 MiB |
| transcribe.cpp, `whisper-small.en` Q8_0 | 477 MiB | 134 MiB | 331 MiB |

The columns are the kernel's `Rss`, `Pss_Anon` and `Pss_File` for the process. `Pss_File`
counts every mapped file, the runtime's libraries as well as the weights: about 75 MiB of it is
libraries for the engine and 18 to 25 MiB for the other two. Where this note says "private
memory" of a q figure it means the anonymous column; each runtime ran alone in its process, so
none of it was shared. The Windows figures further down are true private memory (`uss`).

The engine memory-maps its weights
([E `README.md` L212](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/README.md#L212)),
so most of a loaded model is page cache the OS can reclaim and share, not private memory.
Windows agrees: resident private memory for Parakeet v2 is 382 MiB on the engine against 1,168
for ONNX Runtime on beast, and 387 against 913 on minibeast; for the 110M model, 126 to 130 MiB
([B], [M]).

**On Metal the weights are held differently** ([A]). By process footprint, which is what
Activity Monitor shows, the engine on Metal holds 161 MiB with v2 at Q4_K_M after a 22 s
dictation, against 1,401 MiB for ONNX Runtime and 759 for faster-whisper; on its CPU path it
holds 456. But Metal wires the weights so the GPU can read them, and that memory is charged to
no process: the system's GPU figure rose by about 615 MiB for v2 at Q4_K_M and 289 for the 110M
model. So a Metal worker with the default model holds about 0.8 GiB while in use, and unlike
mapped weights on a CPU, wired memory cannot be reclaimed while it is held. ggml lets go by
itself: in the one run that waited, the wired memory was back where it started about four
minutes after the last clip, the process stood at 116 MiB, and its next clip was no slower. The
GPU figure is a system-wide difference taken with other apps open, so it is approximate.

**ONNX Runtime grows with the longest clip it has seen, and keeps it**: 972 MiB after load,
1,401 after a 22 s clip, 2,497 after a 50 s one on the M1 Max; the engine grew by about 50
([A]). q's 1,130 MiB was taken after 11 s clips, so it is the low end of what today's Cadent
holds.

### Measured: speed on a CPU

An 11 s clip, seconds, median. Each runtime was given the same thread count; cells are 4
threads / 8 threads. beast's re-run is the better comparison: its first run did not control for
Windows' throttling, which was slowing ONNX Runtime and faster-whisper partway through (next
subsection).

| | beast, first run [B] | beast, re-run, throttling off [B] | minibeast, first run [M] | minibeast, re-run, throttling off [M] |
|---|---|---|---|---|
| ONNX Runtime, Parakeet v2 int8 | 0.296 / 0.255 | **0.227 / 0.172** | 0.246 / 0.178 | **0.189 / 0.202** |
| engine, Parakeet v2 Q8_0 | 0.538 / 0.340 | **0.538 / 0.443** | 0.567 / 0.372 | **0.692 / 0.485** |
| engine, Parakeet v2 Q4_K_M | 0.496 / 0.287 | **0.480 / 0.335** | 0.385 / 0.268 | **0.419 / 0.328** |
| engine, 110M Parakeet Q8_0 | 0.158 / 0.103 | **0.143 / 0.124** | 0.158 / 0.115 | **0.183 / 0.141** |
| faster-whisper, `distil-small.en`, beam 5 | 1.11 / 1.16 | **0.931 / 0.876** | 1.01 / 1.27 | **1.01 / 1.02** |
| engine, `whisper-small.en` Q8_0 | 1.37 / 0.916 | **1.35 / 1.08** | 1.47 / 1.19 | **1.48 / 1.36** |

beast's rows are one process per runtime, three processes and 21 runs per cell in the re-run.
minibeast's first-run Parakeet rows are one process with the runtimes alternating, pinned to
one die, throttling not controlled. Its re-run is one process per row, unpinned, three rounds
and 15 runs per clip, on a busier machine; the engine's rows came out 10 to 30% slower in it,
which is load and the missing pin, not throttling.

On the M1 Max, as the median over Cadent's ten clips rather than one clip ([A]):

| | 4 threads | 8 threads | each runtime's default |
|---|---|---|---|
| ONNX Runtime, Parakeet v2 int8 | 0.320 | 0.211 | 0.285 |
| engine, Parakeet v2 Q8_0 | 0.628 | 0.351 | 0.350 |
| engine, Parakeet v2 Q4_K_M | 0.864 | 0.476 | 0.480 |
| engine, 110M Parakeet Q8_0 | 0.168 | 0.098 | 0.097 |
| faster-whisper, `distil-small.en`, beam 5 | 0.895 | 0.870 | 0.865 |
| engine, `whisper-small.en` Q8_0 | 1.423 | 0.831 | 0.855 |

- **Parakeet v2 really is slower on the engine at equal threads, and by more than first
  reported on both Windows machines.** With throttling off, Q8_0 takes 2.0 to 2.6 times as
  long as ONNX Runtime on beast (1.3 to 2.3 in its first run) and 1.7 to 3.7 times on minibeast
  (2.0 to 3.4 in its first run); 1.7 to 2.0 on the M1 Max. Q4_K_M takes 1.6 to 2.1 times on
  beast, 1.4 to 2.3 on minibeast and 2.3 to 2.7 on the M1 Max. The first runs understated the
  gap because ONNX Runtime was partly throttled in them. One caution the other way: the
  engine's rows came out slower in both re-runs, on busier machines, so the true ratios sit
  somewhat under the re-run figures. No configuration at 11 s or longer, on any machine, had
  the engine level or ahead at equal threads. q's first 1.3 to 1.9 was the same result, not an
  effect of its load; idle, it is 1.2 to 1.7.

- **Which quantisation is faster depends on the chip.** On the x86 machines Q4_K_M is: by 1.1
  to 1.4 times on beast, 1.4 to 1.5 on minibeast and about 1.25 on q. On Apple silicon Q8_0 is,
  by 1.4 times, and the project's M4 and M4 Max figures agree. x86 is not unanimous either: the
  project's Ryzen 4750U figures have Q8_0 ahead by a few percent.
- **The 110M Parakeet is as fast as ONNX Runtime's v2 or faster**, from level to 2.9 times: 1.4
  to 1.9 on beast and 1.0 to 1.8 on minibeast in the re-runs, 1.9 to 2.9 on the M1 Max.
- **Whisper is close, and which is ahead depends on the machine.** On beast with throttling
  off, `whisper-small.en` on the engine takes 1.3 to 1.5 times as long as `distil-small.en` on
  faster-whisper at 4 threads and 1.2 at 8. The first run had the engine ahead at 8 threads;
  that was faster-whisper being throttled. On minibeast the ratio is 0.6 to 1.5 by clip length
  and thread count, and on the M1 Max the two are level at their defaults (0.855 against 0.865
  s). q's 13.5 s against 7.2 s did not reproduce anywhere. `distil-small.en` also dropped text
  on minibeast's clips (78 characters against 108 on the 11 s one), as it did on `jfk.wav`, and
  took 3 to 9 s on the two longest clips on the M1 Max and on minibeast.
- **minibeast's first-run swing was mostly throttling.** That run gave ratios from 2.1 to 5.1
  for one clip, unexplained at the time. The re-run reproduced it with each process opted out,
  left alone and forced in ([M]): throttling slows ONNX Runtime 1.2 to 1.9 times there and
  leaves the engine alone, which moves the ratio between 2.0 and 3.7 and so covers everything
  up to 3.4. The first run's state was not recorded, so this is a match and not proof.
- **The 5.1 is something else, and is open.** Pinned to the chip's second die the engine takes
  about 1.3 s for the 11 s clip, twice its time on the first die, whatever the throttling;
  ONNX Runtime did badly there once as well (1.43 s). Windows was leaving that die idle and
  nothing unpinned landed on it. Why is not known. The Windows wheel also has no Zen 4 or
  Zen 5 build, and picked its `cascadelake` tier on this chip.

### Windows throttles background processes, and the runtimes take it differently

This came out of beast's re-run ([B]), and it changes how every Windows CPU figure for today's
runtimes should be read.

**Measured, on beast:**

- **What it is.** Windows 11 lowers the power priority of a process it treats as background
  (EcoQoS). On this hybrid CPU that moves the process's threads onto the efficiency cores once
  it has worked for a few seconds. In one process ONNX Runtime did the 11 s clip in 0.22 s
  seven times, then in 0.60 s every time after.
- **Which runtimes it hits.** ONNX Runtime and CTranslate2, by 2 to 7 times, including ONNX
  Runtime's DirectML and CUDA paths. Not the engine: ggml asks Windows not to throttle its
  worker threads, and every engine row, on CPU, Vulkan and CUDA, was the same either way.
- **It is a setting, not load.** Opting the process out with one `SetProcessInformation` call
  gave the fast time throughout; forcing it in gave the slow one throughout.

| 11 s clip unless marked | throttling off | as Windows left it |
|---|---|---|
| ONNX Runtime, v2, as Cadent calls it (default threads) | 0.62 | **2.71** |
| ONNX Runtime, v2, 4 threads | 0.23 | 0.22, then 0.60 |
| faster-whisper, `distil-small.en`, 4 threads | 0.94 | 0.95, then 1.9 |
| engine, v2 Q8_0, 4 threads | 0.54 | 0.54 |
| ONNX Runtime on DirectML, v2, median over eight clips | 0.46 | 0.94 |

**Not measured; inferred:**

- **Whether Windows throttles Cadent.** The bench processes were console scripts. Cadent has
  a tray icon, a pill and an open microphone, and Windows decides per process. `cadent/` makes
  no call that opts out. If Cadent is treated as the scripts were, then on a hybrid Intel CPU
  today's Parakeet on the CPU costs 2 to 3.5 s a dictation where 0.3 to 0.75 s is available,
  and DirectML costs 0.9 s where 0.46 s is. If it is not, the "throttling off" columns
  describe it. One call at start-up would settle it either way, for today's app and whatever
  is decided here.
- **How it meets real use.** The bench saw the slow-down arrive after seconds of continuous
  work. Dictation is bursts of under a second, minutes apart. Which state that leaves a
  process in is unknown.
- **Other CPUs: now measured on one.** minibeast has one kind of core, and there throttling
  slowed ONNX Runtime by 1.2 to 1.9 times, milder than beast's 2 to 7, and again left the
  engine alone ([M]). Left alone by Windows, its processes were throttled in some runs and not
  in others.
- **The proposed worker.** A windowless child process is exactly what Windows treats as
  background, so a worker should be assumed throttled. On this engine that is free for
  transcription, which is the measured part: its as-is rows did not move. What is inferred is
  the rest. Anything the worker does off ggml's threads would be throttled, and the cleanup
  worker runs llama.cpp on its own copy of ggml, which was not checked for the same opt-out.
  The cheap answer is for each worker to opt its process out when it starts.

**Which comparison applies to Cadent.** `cadent/stt.py` sets no thread count for either
runtime:

- `onnx_asr.load_model(...)` is called with no session options, so ONNX Runtime sizes its own
  pools, one per session.
- `WhisperModel(...)` is called without `cpu_threads`, which faster-whisper documents as "4 by
  default"; beast's default row matched its 4-thread row.
- The engine's own default is a thread per core. In a Cadent built on it, the count is Cadent's
  to choose.

At those defaults, on beast, the order flips for Parakeet v2 ([B]):

| Default threads, beast | 3.5 s | 11.0 s | 19.1 s |
|---|---|---|---|
| ONNX Runtime, v2 int8, as Cadent calls it: first run | 0.317 | 0.629 | 0.709 |
| the same: re-run, throttling off | 0.290 | 0.622 | 0.750 |
| the same: re-run, as Windows left it | **2.04** | **2.71** | **3.45** |
| engine, v2 Q8_0, its default: first run | 0.162 | 0.345 | 0.617 |
| the same: re-run, either way | 0.165 | 0.442 | 0.774 |
| engine, v2 Q4_K_M, its default: re-run, either way | 0.130 | 0.336 | 0.550 |

There are three comparisons here, all true, and they answer different questions.

- **Equal threads, throttling off** says the engine's CPU kernels are slower than ONNX
  Runtime's for this model, by 2.0 to 2.6 times on beast. That is the one to plan on.
- **Default threads, throttling off** says what a user of today's Cadent on beast sees if
  Windows leaves Cadent alone. The engine at Q8_0 takes 0.57, 0.71 and 1.03 of ONNX Runtime's
  time across the three clips (0.51, 0.55 and 0.87 in the first run), and Q4_K_M is ahead at
  all three. The reason is ONNX Runtime's default pool, which is slow and erratic on a 24-core
  hybrid CPU even unthrottled: its 11 s clip ranged from 0.26 to 0.70 s, where its 8-thread
  setting takes 0.17 s. That is a property of beast, not of the engine. On the M1 Max the
  defaults do not flip it: the engine takes 8 threads, ONNX Runtime about 5, and ONNX Runtime
  is still ahead, 0.285 against 0.350 s ([A]). On the Ryzen AI Max+ 395,
  `linux-parakeet-cpu-bench.md` found ONNX Runtime's default pool as fast as 8 threads.
- **Default threads, as Windows left it** has the engine 5 to 13 times faster. It applies only
  if Windows throttles Cadent as it throttled the bench, which is not established.

Either way today's Cadent has two cheap gains on a machine like beast that do not depend on
this decision: capping ONNX Runtime's threads, and opting out of throttling if it turns out to
be throttled. [B] has 2.71 s falling to 0.62 s and then to 0.17 s for an 11 s clip.

**On an old CPU the gap is seconds, not tenths.** q, re-measured near idle on 2026-12-29, the
same 11 s clip, one process per row, best of six, three rounds:

| q (Zen 1, 4 cores, no VNNI) | 4 threads | 8 threads | private (anonymous) memory |
|---|---|---|---|
| ONNX Runtime, Parakeet v2 int8 | 1.8 to 2.0 s | 1.85 s | 1,110 to 1,150 MiB |
| engine, Parakeet v2 Q8_0 | 3.05 s | 2.64 s | 393 MiB |
| engine, Parakeet v2 Q4_K_M | 2.49 s | 2.28 s | 393 MiB |
| engine, 110M Parakeet Q8_0 | **0.70 s** | **0.60 s** | 168 MiB |

The engine's v2 takes 1.2 to 1.7 times as long as ONNX Runtime's here, the same direction as
on the modern CPUs and a smaller ratio than beast's. Nothing but the 110M model is under a
second. The first q figures in earlier versions of this note (3.8 to 5.1 s for Q8_0, 1.1 s for
the 110M model, 7.2 s for `distil-small.en`) were taken with the box loaded and are 1.3 to 1.7
times these; `distil-small.en` was not repeated.

### Measured: accuracy on Cadent's own set

The 73 utterances and scoring of `scripts/bench_parakeet.py --wer`, 1,150 words. `--wer`
itself only knows today's two engines, so the bench drove each runtime from a separate script
that reuses that file's samples, normalisation and edit count (`wer.py` in [B]):

| | runtime | errors | WER |
|---|---|---|---|
| Parakeet v2 int8 | ONNX Runtime, CPU | 32 | 2.78% |
| Parakeet v2 Q8_0 | engine: CPU, Vulkan and CUDA | 32 | **2.78%** |
| Parakeet v2 Q4_K_M | engine: CPU / Vulkan | 34 / 35 | 2.96% / 3.04% |
| 110M Parakeet Q8_0 | engine: CPU / Vulkan | 50 / 51 | **4.35%** / 4.43% |
| `whisper-small.en` Q8_0, greedy | engine: CPU and Vulkan | 70 | 6.09% |
| `distil-small.en`, beam 5 (today's default) | faster-whisper | 72 | 6.26% |

One error is 0.09 points, so the three Parakeet v2 rows cannot be told apart; the gaps to the
110M model and to Whisper are real. Two limits: this is clean read speech (LibriSpeech), which
says nothing about noise, accents or a poor microphone; and it is 73 utterances.

**Metal changes nothing** ([A]). On the M1 Max the same set scores 2.78% for v2 at Q8_0, 3.04%
at Q4_K_M and 4.35% for the 110M model on Metal, each within one error of that machine's CPU
path and of beast. Today's two runtimes scored 2.96% (ONNX Runtime) and 6.52%
(`distil-small.en`) there, two and three errors off beast's.

### The ONNX files changed under the baseline

`istupakov/parakeet-tdt-0.6b-v2-onnx` was re-exported between 2026-12-16 and 2026-12-23, and
Cadent names no revision when it fetches it (`_fetch_weights` in `cadent/stt.py`). Three things
follow ([B], [M]):

- **The current files fail on DirectML** at the first encode (`Reshape node 'node_view'`), for
  v2 and v3, with the same runtime DLLs the installed Cadent ships. Driven through
  `make_engine(..., "auto")`, the old files land on `directml` and the current ones on `cpu`. A
  new download of Parakeet on Windows therefore runs on the CPU with only a log line to say so:
  a new install, or an existing one fetching that model for the first time. **Installs that
  already have the files are not affected**, because `cadent/app.py` loads with
  `local_files_only=True` first; the Cadent on beast has started three times since the change
  and still has the old files. (This corrects the first version of [B], which said existing
  installs were exposed too.) Revision `5ac8d5d6` is the last v2 one that runs on DirectML.
  This is being handled separately.
- **The current files are faster on a CPU and hold more memory** than the old ones: 0.23 s
  against 0.34 s at 4 threads in beast's re-run (0.30 against 0.41 in its first run), and 1,168
  against 972 MiB private. Every ONNX Runtime CPU figure in this note, q's included, is the
  current export; a long-standing install has the old one. The first run had the engine at 8
  threads level with the old files. The re-run does not: with throttling off Q8_0 takes 1.6 to
  1.7 times as long.
- **The DirectML figures in §3 are the old files**, since they are the only ones that run.

## 5. Features Cadent depends on

| Feature | Cadent today | transcribe.cpp |
|---|---|---|
| **Vocabulary, Whisper** | `hotwords=` into the previous-context slot, 223-token budget (`vocab-biasing.md`) | `vocabulary=[...]`, rendered as a comma-separated list into the same slot with the same 223-token budget, shared with any context prompt ([E `whisper-small.en.md` L13](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/models/whisper-small.en.md#L13)). Same mechanism, so the same weak-on-distil caveat applies |
| **Vocabulary, Parakeet** | none (`supports_hotwords = False`); post-correction only | **Phrase boosting** on the TDT and RNN-T decoders: terms become an Aho-Corasick automaton over token ids and a started match earns a logit bonus. It "changes which word is written, never whether one is", and is bit-exact with no terms ([E `prompting.md` L28](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/prompting.md#L28)). Offline only; streaming ignores it. The second-largest consumer patches this (rescoring, a default boost of 1.5 in place of 3.0), so the shipped default is not settled |
| **Token counting** | `count_tokens` under the model's tokenizer | `transcribe_tokenize` / `Model.tokenize` ([E `transcribe.h` L2522](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/include/transcribe.h#L2522)) |
| **VAD** | `vad_filter=True` (Silero inside faster-whisper); none for Parakeet | Not a flag. Silero VAD v6.2 is a separate 1.2 MB GGUF model with its own session; the caller scores the audio and slices it ([E `vad.md`](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/vad.md)). It resolves to CPU. Whisper also has a no-speech threshold in its extension struct |
| **Language** | `language="en"` | `language=` per run; an unsupported code is an error. Parakeet v3 accepts the hint but it "does not change the output" ([E `parakeet.md` L191](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/models/parakeet.md#L191)) |
| **Decoding** | beam 5 for Whisper | **Greedy only**, with Whisper's temperature fallback ([E `whisper.h` L132](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/include/transcribe/whisper.h#L132)). No `beam` appears anywhere under `src/arch/whisper/`. It did not cost accuracy where measured: greedy `whisper-small.en` scored 6.09% against beam-5 `distil-small.en`'s 6.26% ([B]) |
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

**Download size.** Measured on the shipped macOS build: `Cadent-0.7.0-arm64.dmg` is 114 MiB
and unpacks to a 281 MiB app (the full table is in `native-host-language.md` §1).

| In the macOS app today | Unpacked | Compressed (zlib) |
|---|---|---|
| ONNX Runtime and `onnx_asr` | 72 MiB | about 18 MiB |
| PyAV (FFmpeg; a faster-whisper dependency Cadent never uses to decode anything) | 48 MiB | 21 MiB |
| `tokenizers`, CTranslate2, faster-whisper | 14 MiB | 4 MiB |
| **Speech runtimes, total** | **134 MiB (48% of the app)** | **about 43 MiB** |
| transcribe.cpp, which would replace them | 9.5 MiB | 2.8 MiB |

On Windows the split is the same. The installed 0.7.0 tree is 436 MiB ([B]; [M] has the same
figures from 0.6.0), with LZMA per group summing to 110 MiB against a 107 MiB installer:

| In the Windows install today | Unpacked | LZMA |
|---|---|---|
| ONNX Runtime with DirectML, and `onnx_asr` | 69.7 MiB | 18.5 MiB |
| PyAV (FFmpeg) | 66.5 MiB | 18.5 MiB |
| CTranslate2, `tokenizers`, faster-whisper | 67.5 MiB | 13.1 MiB |
| **Speech runtimes, total** | **203.7 MiB (47%)** | **about 50 MiB** |
| transcribe.cpp with Vulkan, which would replace them | about 53 MiB | 18.3 MB as a wheel |

On Linux the wheel is 65 MB unpacked, and what leaves includes `onnxruntime-gpu` at **335 MB
installed** (measured in the existing venv).

As a third engine it would add those 9.5 to 65 MB and remove nothing.

**One process with `llama-cpp-python`, or a subprocess?** Both carry their own ggml.

- **Linux x64: measured here, they coexist.** `llama-cpp-python` 0.3.38 (Vulkan wheel) and
  `transcribe-cpp` 0.6.0 each loaded a model and ran, in both orders and interleaved, on CPU,
  in one process. The two ggml copies have different sonames (`libggml.so.1` against
  `libggml.so`), both sets were mapped, and an `LD_DEBUG=bindings` trace showed no ggml symbol
  bound across the two (2,829 of the engine's bindings went to its own copy; the only crossings
  were C++ runtime weak symbols). This held even though `llama_cpp` loads its libraries
  `RTLD_GLOBAL`. Not tested: both on Vulkan at once.
- **Windows: measured, they do not** ([B]). Both wheels ship `ggml.dll`, `ggml-base.dll` and
  `ggml-vulkan.dll`, `transcribe.dll` imports the first two by bare name, and Windows can
  resolve an import to a DLL "with the same module name" that "is already loaded into memory (no
  matter which folder it was loaded from)"
  ([DLL search order](https://learn.microsoft.com/en-us/windows/win32/dlls/dynamic-link-library-search-order)).
  That is what happens. With `llama_cpp` loaded first, `import transcribe_cpp` fails
  (`WinError 127`). With the engine first, `llama.dll` is handed the engine's `ggml.dll` and
  `ggml-base.dll`; on CPU it then runs, on another project's build, and on Vulkan the LLM fails
  to load. Whichever loads second breaks.
- **macOS: measured, they coexist** ([A]). The engine with Parakeet v2 on Metal and Qwen3-4B
  loaded by `cadent.cleanup.Cleaner` on Metal ran in one process in both orders, taking turns,
  neither slowing the other. Two sets of ggml libraries were loaded under different file names
  (`libggml.dylib` and `libggml.1.dylib`), as on Linux. `llama-cpp-python` was a source build,
  as Cadent's is there. Both generating at the same moment was not tried.
- **macOS: a process that exits with a Metal model still open aborts** ([A]).
  `GGML_ASSERT([rsets->data count] == 0)`, exit 134, from either library by itself; closing the
  model first exits cleanly in every combination. Sharing a process does not cause it. [A]'s
  second run narrowed this for the engine: a plain Python script does not abort, because the
  binding closes the model at shutdown, and a Rust program closes it when the value is
  dropped; the abort needs a model deliberately kept open. With `llama-cpp-python` loaded the
  process still aborts unless the LLM is closed first, and the backtrace is in llama.cpp's
  library. `Cleaner.unload` only drops its reference, so today's Cadent may already hit this
  when it quits on a Mac with cleanup loaded. That was not checked.

- **What others do.** The largest dictation app on this engine runs it in a child process, for
  crash isolation rather than for ggml: "A GPU driver fault, `GGML_ASSERT` abort, or hang then
  kills only the worker", with a retry in a CPU-only worker. The coding-agent app does the same
  and notes that teardown during in-flight inference segfaults, so it kills the worker instead.
  Projects that statically link two ggml copies report the linker rejecting or silently merging
  them (`native-host-language.md` §4).

So while `llama-cpp-python` and the engine are both in one Python app, one of them has to be in
another process on Windows, and the engine is the one whose users already do that. On macOS and
Linux nothing forces a worker for ggml's sake. What the Mac adds is a different argument:
whichever process holds a Metal model has to close it before it exits, on every path out, or it
aborts. In a worker that is one place to get right, and a mistake there is a dead child process
where in-process it is Cadent ending in a crash report. A worker also fits how Cadent loads
speech today: off the GUI thread, one transcription at a time. The binding enforces one compute
call at a time per model in any case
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

### Behind the seam

`SttEngine` in `cadent/stt.py` is `transcribe(audio, sample_rate, hotwords) -> str`,
`count_tokens`, `supports_hotwords` and a `device`, and the glossary derives the engine from the
model. The engine fits without bending any of that, in Python today or in whatever replaces it:

- One entry in `ENGINES`, and rows in `SPEECH_MODELS` naming GGUF files. Downloads become one
  file per model, and should name a revision; the ONNX episode in §4 is what happens otherwise.
- `hotwords: str` maps to `vocabulary: list[str]`, and `supports_hotwords` becomes true for
  Parakeet. That is new behaviour: the Settings copy that says Parakeet cannot be biased would
  be wrong.
- `stt_runtimes` becomes `auto`, `cpu` and one GPU rung per platform: `vulkan` on Windows and
  Linux, `metal` on macOS. The landed rung is read back from `model.backend` and
  `model.device`, which is what the rule in `linux-gpu-runtimes.md` wants: landed rungs are
  "read off the runtime and never inferred".
- **The real-encode rule becomes a `try` around load and around `run()`.** Cadent commits to a
  device only after a real encode (`cadent/stt.py`). On this engine an allocation failure
  raises at whichever of the two it happens in, the session stays usable, and `auto` does not
  retry on the CPU by itself except when device initialisation fails (§3, [B]). So the probe is
  what it is today: request the GPU, run a short buffer, and on any exception load again with
  `backend="cpu"`. What it cannot catch is unknown: a lost device or a driver reset was not
  provoked, and the apps that ship this engine treat that as a process death.
- **A thread count, chosen by Cadent.** The engine's default is a thread per core, and its
  threads spin while they wait. On all three modern machines 8 threads beat 4; one consumer
  uses half the cores. Physical or performance cores, capped at 8, is the place to start.
- **A worker that starts at launch.** Both GPU backends compile shaders once. Vulkan does it at
  the first run, for 3 to 4 s per machine. Metal does it when the library initialises, for
  about 5 s per app, before any model is named (§3). A warm-up transcription hides the first and
  not the second, so the rule that covers both is to start the worker in the background as soon
  as Cadent launches (initialise, load, run one short buffer) and not at the first key press.
  On a first launch that sits behind the wizard and a model download, which take far longer.
  Cadent already spends a disclosed load window this way for cleanup (`Cleaner._warm_up`).
- **An idle unload, which matters less on a Mac.** Load plus a first run from a cold file is
  0.4 to 0.7 s for Parakeet v2 on Windows, 0.15 to 0.19 s on Metal, and about 0.2 s or less for
  the 110M model anywhere (§3). So a worker can drop its model, or exit, after a spell of disuse and
  be back before the user has finished speaking. On Windows and Linux that returns the model's
  private and GPU memory. On a Mac ggml has already given the GPU's share back after a few idle
  minutes, and what unloading adds is the worker's own 120 to 160 MiB. A slow disk is
  unmeasured.
- **A worker that opts out of Windows' throttling.** A windowless child process is what
  Windows treats as background (§4). The engine's own threads already opt out, and its times
  did not move when throttled, so this is insurance for whatever else the worker does and for
  the cleanup worker, whose llama.cpp was not checked. It is one call at start.
- **A worker that closes its model before it exits.** On macOS a process that ends with a
  Metal model left open aborts (§6). The bindings close it in the ordinary course, so this is
  a rule for the paths that are not ordinary, and above all for the cleanup worker, where the
  abort is llama.cpp's. The orderly path is close, then exit; the other safe path is to be
  killed outright, which is what one consumer does.

- **Streaming does not fit the seam.** It needs a second method, a session that lives across
  the hold, and an injection path that types `committed` text as it arrives. That is a feature
  with its own design, not part of adopting the engine.

### What ADR 0003 becomes

ADR 0003 gives macOS one speech rung, the CPU, for two reasons: CTranslate2 has no Metal
backend, and ONNX Runtime's CoreML provider crashes on Parakeet. Both reasons belong to
runtimes this recommendation removes. With them gone, macOS gets the ladder every other
platform has: `auto` tries Metal and proves it with a real encode, and `cpu` sits beneath. What
the ADR already says about cleanup (Metal underneath, nothing to download, no pack) then
describes speech as well. Four of its consequences would need revisiting in the ADR that
replaces it:

- the hidden runtime combo and the sanitising of stray `cuda` and `directml` values;
- Parakeet's probe-then-discard, which was ONNX Runtime's problem;
- the Recommended chip for Parakeet v2 at 16 GB of RAM, which was set against a CPU time of
  0.30 s and against ONNX Runtime's memory. On Metal the time is 0.13 s and the memory is about
  0.8 GiB in use, so the rule can loosen, but no Mac with 8 GB has been measured;
- "no row is ever disabled", which still holds.

The gain is real and modest: 0.1 s on a ten-second dictation against today's Parakeet, 0.6 to
0.7 s against today's default, with three fewer cores busy and a model that reloads in 0.15 s.

### The ladder it implies

Today's six rows cannot be kept, since three are distil-whisper. The measurements say what
replaces them. Times are for a dictation of 9 to 12 s; CPU is 4 to 8 threads on beast and minibeast.

| Row | Model and file | WER on Cadent's set | Modern x86 CPU | Vulkan | Metal (M1 Max) | Old 4-core CPU (q) | Private memory |
|---|---|---|---|---|---|---|---|
| **Default** | `parakeet-tdt-0.6b-v2`, **Q4_K_M**, 475 MB | 2.96 to 3.04% | 0.27 to 0.50 s | 0.06 to 0.08 s | 0.10 s | 2.3 to 2.5 s | 160 MiB on Metal; 380 to 460 on a CPU |
| **Fastest; the default where the CPU is slow and no GPU works** | `parakeet-tdt_ctc-110m`, Q8_0, 135 MB | 4.35% | 0.10 to 0.16 s | 0.03 to 0.04 s | 0.05 s | 0.6 to 0.7 s | 130 to 190 MiB |
| Multilingual | `parakeet-tdt-0.6b-v3`, Q4_K_M, 485 MB | not measured (catalog: 1.98% against v2's 1.72%) | not measured | not measured | not measured | | |
| For comparison, today's default | `distil-small.en` on CTranslate2, 336 MB | 6.26 to 6.52% | 0.9 to 1.3 s; 1.3 to 1.9 s on beast when Windows throttles it | 0.07 s on CUDA | 0.78 s on its CPU | 7.2 s, box loaded | 310 to 760 MiB |
| For comparison, today's recommended | Parakeet v2 int8 on ONNX Runtime, 661 MB | 2.78 to 2.96% | 0.17 to 0.25 s at 4 or 8 threads. As Cadent calls it on beast: 0.62 s, or 2.7 s when Windows throttles it | 0.45 to 0.50 s on DirectML; 0.9 s throttled | 0.22 s on its CPU | 1.8 to 2.0 s | 900 to 1,400 MiB, more after long clips |

- **Q4_K_M stays the default file, on every platform.** The M1 Max run reopened this, so here
  is the whole of it.
  - *Speed on a GPU.* The two are level on Vulkan on both GPUs and on Metal (0.129 against
    0.124 s). That is the path `auto` takes on every Mac and on any PC with a working GPU.
  - *Speed on a CPU.* Q4_K_M is faster on the three x86 machines, by 1.1 to 1.5 times. Q8_0 is
    faster on Apple silicon, by 1.4 times. So the CPU argues for Q4_K_M where a CPU-only user
    actually is, on a PC with no usable GPU, and for Q8_0 only on a Mac whose Metal rung has
    failed.
  - *Accuracy.* Q8_0 made 32 errors in 1,150 words on every backend and machine; Q4_K_M made
    34 or 35. The sign is consistent and the size cannot be resolved: the project's figures on
    2,620 utterances are 1.69% and 1.72%, with overlapping intervals.
  - *What Q8_0 costs.* 255 MB more to download (730 against 475). About 240 MiB more GPU
    memory on Vulkan (734 against 494), and by file size the same again wired on Metal, where
    the system-wide reading was too noisy to show it (650 to 828 MiB against 615). No
    difference in the process's private memory.

  A split by platform would give macOS a download half as large again for no speed on the path
  it takes by default and for two or three errors per thousand words that the evidence cannot
  confirm, and it would put a platform fact into the model registry. Q8_0 everywhere would
  also slow the x86 CPU path by 1.1 to 1.5 times. Neither is worth it on these numbers. What
  the evidence does not settle is whether the accuracy step matters in use. On clean read
  speech it is 0.03 points over 2,620 utterances, which nobody would notice; whether it widens
  on real dictation is unmeasured, and only a set recorded that way would show it.

- **On a GPU the default is always v2.** At under 0.1 s there is nothing left for the 110M
  model to save.
- **On a CPU the default depends on the CPU, and beast's re-run does not move the line.** The
  gap to ONNX Runtime widened there to 1.6 to 2.1 times for this file, but because ONNX Runtime
  got faster once it was not throttled, not because the engine got slower. What decides the
  default is the engine's own time against the one-second bar, and that is where it was. On a
  modern x86 CPU v2 at Q4_K_M costs 0.3 to 0.5 s for an 11 s dictation, about twice ONNX
  Runtime's time and well inside Cadent's one-second bar. On q it costs 2.3 to 2.5 s, and only
  the 110M model, at 0.6 to 0.7 s, is under a second. Where the line between them falls (cores, and which generation) is the one thing `hardware.suggest_for_this_machine`
  would need that nobody has measured: there is no data point between a 2018 embedded 4-core
  and two 2023 to 2025 flagships (§9).
- **The 110M model is a better "Fastest" row than anything Cadent has had.** It is more
  accurate than today's default (4.35% against 6.26%), six to ten times faster on a CPU, and
  about 40% of the download and of the memory. Today's stack cannot offer it:
  `onnx-asr` 0.13 does not list it and the ONNX publisher has not exported it ([B]).
- **No Whisper row.** `whisper-small.en` on the engine matches `distil-small.en` for accuracy
  (6.09% against 6.26%) and roughly for speed, so the engine could carry a Whisper row. But the
  110M Parakeet beats both on every axis measured, so for English dictation a Whisper row is
  weight with no return. The reasons to keep one would be ones these measurements cannot see:
  speech that is not clean and read aloud, or a language Parakeet does not cover.
- **Granite Speech 470M is a model to measure, not yet a row.** A pure-Rust engine running it
  scored 1.91% on Cadent's set, 22 errors against Parakeet v2's 32, with 0.21 s for an 11 s
  clip at 8 threads on beast ([R]). Ten words on 73 clean utterances do not separate two
  models, and the project's own figures point both ways: Granite ahead on LibriSpeech (1.33%
  against 1.69%), behind on FLEURS (4.61% against 4.11%). This engine already publishes the
  same model as a GGUF, at 506 MB or 279 MB, so the next step needs no new dependency: score it
  through this engine on Cadent's set and on real dictation, and time it on a slow CPU beside
  the 110M Parakeet (§9).
- A streaming row (`parakeet-unified-en-0.6b`) can follow once its licence has been read and
  streaming has a design.

### What goes, and what is lost

| Goes | |
|---|---|
| Python packages | `faster-whisper`, `ctranslate2`, `av`, `tokenizers`, `onnx-asr`, `onnxruntime-directml`, `onnxruntime-gpu`, and the `[tool.uv] override-dependencies` that arbitrates the last two |
| **The GPU support pack, entirely** | The cuBLAS 12 pack (550 to 600 MB) and the Parakeet CUDA 13 pack (1.3 GB) with its R580 driver floor. Vulkan was faster than CUDA in either runtime on the one NVIDIA card measured, so the engine's CUDA wheel is not taken up either. With the pack go its wizard page, tray items and `gpu_pack.py` |
| Probes and workarounds | `dx12_gpu_present` and the NVIDIA driver probes; probe-then-discard and its 5 to 12 s Parakeet load; the DirectML per-length plan cost; the `RTLD_LOCAL` preload that keeps cuBLAS 12 and 13 apart |

| Lost | |
|---|---|
| CPU speed on Parakeet v2 | 1.4 to 2.7 times slower than ONNX Runtime at equal threads for the default file, with throttling out of the picture. On a modern CPU that is 0.1 to 0.3 s on an 11 s dictation. As today's Cadent actually runs ONNX Runtime on a hybrid CPU, with no thread cap and perhaps throttled, the engine is level or faster (§4). On an old CPU the answer is the 110M row, at some cost in accuracy against today's Parakeet (4.35% against 2.78%) |
| The Whisper and distil-whisper rows | Including today's default, which the 110M row betters on every measure taken |
| Beam search | Greedy only; no accuracy cost where measured |
| DirectML | Nothing: Vulkan is 5 to 10 times faster on both GPUs measured, DirectML slows by half again when Windows throttles the process, and it does not run the current ONNX files |
| CUDA | Nothing on the 4090. Unmeasured on older NVIDIA cards and under Linux |
| Independence from one maintainer | Two mature runtimes are exchanged for one young one |

### A pure-Rust engine, `wavo`: measured on four machines, and not taken up

[R] asked whether a Rust Cadent would do better with an engine that has no C or C++ in it. It
found one worth taking seriously, [`wavo`](https://crates.io/crates/wavo) 0.11.1 (MIT), which
reads the same Parakeet v2 Q8_0 GGUF this engine publishes, and measured it on beast. It has
since been run on q (here), on agentx ([A]) and on minibeast ([M]), on the last two beside this
engine and ONNX Runtime in the same sessions. This subsection reviews those measurements and
settles where `wavo` stands.

**Where each wins, at equal accuracy.** Every `wavo` and engine row below is the same Q8_0
file and the same 32 errors in 1,150 words (31 on the Neural Engine); ONNX Runtime's int8
export makes 32 to 34.

| Machine and device | `wavo` | this engine, same file | ONNX Runtime | Who wins, and by how much |
|---|---|---|---|---|
| **beast, CPU**: i9-13900KS, AVX-VNNI. 11 s clip, 8 threads, throttling off | 0.131 s | 0.443 s | 0.172 s | **`wavo`**: 2.4 to 3.4 times faster than the engine across clips, 1.2 to 1.5 times faster than ONNX Runtime |
| **minibeast, CPU**: Zen 5, AVX-VNNI. Same clip and settings | 0.148 s | 0.485 s | 0.202 s | **`wavo`**: 1.8 to 3.9 times faster than the engine. Against ONNX Runtime, 1.2 to 1.6 times faster at 8 threads and at defaults, level or behind at 4 |
| **agentx, CPU**: M1 Max, NEON dot product. Median of ten clips, 8 threads | 0.299 s | 0.351 s | 0.210 s | **ONNX Runtime**, 1.1 to 1.6 times faster than `wavo`. `wavo` is 1.1 to 1.2 times faster than the engine |
| **q, CPU**: Zen 1, AVX2 and no VNNI. 11 s clip, 8 threads | 2.03 s | 2.64 s | 1.85 s | **ONNX Runtime**, 1.1 times faster than `wavo`. `wavo` is 1.3 to 1.4 times faster than the engine |
| **beast, GPU**: RTX 4090, Vulkan. 9.3 s clip | 0.033 s | 0.061 s | 0.46 s on DirectML | **`wavo`**, 1.6 times at the median length; level on clips under 4 s |
| **minibeast, GPU**: Radeon 8060S, Vulkan. Median of ten clips | 0.163 s | 0.090 s | 0.43 s on DirectML | **the engine**, 1.3 to 2.0 times faster on every length |
| **agentx, GPU**: Metal. Median of ten clips | 0.118 s | 0.124 s | n/a | **Level** back to back. After an 8 s pause the engine by 1.1 times (0.122 against 0.139 s for an 8 s clip) |
| **agentx, Neural Engine** | 0.092 s | none; 0.124 s on Metal | n/a | **`wavo`** back to back. After a pause the engine on Metal by 1.5 times (0.122 against 0.183 s) |
| **Private memory, CPU**, all four machines | 696 to 830 MiB | 385 to 453 MiB | 909 to 1,406 MiB | **the engine**: `wavo` holds 1.8 to 1.9 times as much |
| **Memory, Metal**: footprint in use; after idling | 770; 764 MiB | 158; 116 MiB | n/a | **the engine**, by five times in use and more when idle |
| **Memory, Vulkan** | 63 to 133 MiB private; 774 MiB on the GPU (Radeon) | 85 to 211 MiB; 755 MiB | n/a | **Close** |

For scale, this engine's own smaller files change the CPU rows: on minibeast its 110M model
takes 0.141 s at 8 threads, as fast as `wavo`'s v2 or faster, at 4.35 to 4.52% WER, and its
Q4_K_M file 0.328 s. `wavo` can load neither.

**What the pattern is.** `wavo` is fast where it has a kernel written for the hardware and
ordinary where it does not.

- **On a CPU the lead is one instruction.** It is VNNI on x86 and the dot product on Arm.
  With that path switched off (`WAVO_KERNELS=portable`), `wavo` is within 18% of this engine
  on minibeast from 11 s up and slower at 3.5 s, and 1.2 times slower than this engine on the
  M1 Max ([M], [A]). q, which has no VNNI, shows the same thing from the other side.
- **On a GPU the lead is one vendor.** `wavo`'s fast Vulkan kernels cover NVIDIA and Linux's
  RADV driver. On the Radeon under Windows it reports its portable kernels, and this engine,
  which uses the AMD driver's cooperative-matrix extension, is ahead. On Metal the two are
  level.
- **Memory is the same everywhere.** `wavo` copies the weights where this engine maps them.
  On Metal that copy was still 764 MiB after five idle minutes, where this engine had fallen
  to 116.

**Review of the measurements.** What holds up:

- **It is pure Rust as [R] defines it.** `cargo tree` on the crate without default features
  shows 60 to 71 crates per target and no `cc`, CMake, bindgen or `ring`; the only `-sys`-style
  crates are `libc` and `renderdoc-sys`, which declare functions and compile nothing. There is
  no BLAS. The matrix work is its own, `src/cpu/gemm.rs`. Built here on q, with no network and
  no C compiler involved, in 2 minutes 47 seconds.
- **The rows are like for like in what they time.** Every engine goes through the same
  harness: one warm-up clip, then raw 16 kHz samples in and text out, the same clips and the
  same GGUF file. [A] and [M] ran their baselines in the same session, interleaved, which
  removes the weakness of [R], whose baselines came from an earlier session across a restart.
- **The thread counts are real.** `wavo` has no thread setting; all three benches use one
  added line in the single function every kernel takes its count from. Unpatched it uses
  every logical CPU.
- **The accuracy figure is the same measurement** on every machine: the same 73 utterances,
  normalisation and edit count.

What is weak:

- **The "after a pause" rows on the Mac rest on few samples.** Two processes each, six samples
  at 8 s and two each at 2 s and 40 s, with the cause not traced ([A]). An earlier process
  agrees, so the direction is sound: a dictation follows a pause, and after one `wavo` is not
  faster than this engine on a Mac. The sizes are 0.02 s on Metal and 0.06 s on the Neural
  Engine for an 8 s clip, which no one would notice. No pause longer than 40 s was tried, and
  this engine lets go of its GPU memory after about four minutes, so a long pause is unmeasured
  for both.
- **The Radeon result is `wavo`'s limit, not a set-up fault and not all this engine's merit.**
  `wavo` ran correctly and on Vulkan; it has no fast path for that driver, and refuses one
  when forced ("Matrix8 can't run on AMD Radeon"). With this engine's cooperative matrices
  turned off as well, it is still ahead, 0.138 s against 0.173 s, on one process. Two cautions:
  a game and a video encode were using that GPU during the runs, and it is one integrated AMD
  GPU.
- **[R]'s own numbers for this engine looked worse than its benches**: a Vulkan load of 1.14 s
  against 0.60 s, and GPU memory of 1.6 to 3.5 GiB against 734 MiB. Neither recurred on
  minibeast, where GPU memory stayed at 755 to 777 MiB.
- **Asserted, not measured:** that this engine uses the Arm dot product on its hot path ([A]
  found the code in the library, which is not the same); that minibeast's milder throttling is
  because it has no efficiency cores; why either of `wavo`'s Mac backends slows after a pause.
- **Build time is open.** `wavo` built faster than this engine's crate on beast (50 s against
  99 s) and slower on minibeast (140 s against 42 s), one build each.

**The decision: `wavo` drops out.** It is not shipped, not made a CPU-only path, and not
carried in the prototype. The seam stays engine-neutral, which costs nothing, so the decision
can be revisited without rework.

- **Why not a second engine that `auto` chooses.** To use `wavo` only where it wins, `auto`
  would have to pick the engine by GPU vendor and by CPU instruction set: `wavo` on an NVIDIA
  GPU, this engine on AMD, Intel and Apple GPUs; on a CPU, `wavo` only with VNNI. It would
  need a second model file as well, since `wavo` cannot read the Q4_K_M default: 730 MB beside
  475 MB. And it would carry two engines' failure handling, with `wavo` needing its own
  opt-out from Windows' throttling.
- **What that buys.** On the 4090, 0.03 s a dictation. On a VNNI CPU with no usable GPU, about
  0.2 s against this engine's Q4_K_M file (0.15 against 0.33 s for an 11 s clip on minibeast),
  for 310 MiB more private memory. The default path on most machines is a GPU, where `wavo`
  wins on one vendor by an amount nobody can perceive and loses on another.
- **Why not CPU-only where VNNI exists.** Those are recent CPUs, and nearly all of them come
  with a GPU this engine already uses: on minibeast this engine on the Radeon takes 0.08 s for
  a clip of the length `wavo` does in 0.15 s on the CPU. The machines that are left on the CPU are mostly
  older ones without VNNI, where `wavo` has little lead and this engine's 110M model is the
  better answer.
- **By the first criterion it loses outright.** Memory with a model loaded is what a lean
  Cadent is judged on first, and `wavo` holds about twice this engine's on a CPU and five
  times on Metal, and does not give it back while idle.

**What the smaller advantages are worth on their own.** Not enough to carry it.

- **A faster first run** (under 1 s against more than 5 s on Metal; 1.3 to 2.2 s against 2.7
  to 4.2 s on Vulkan). It is paid once, and the plan already starts the worker at launch,
  behind the wizard and a model download. On the Radeon `wavo`'s shaders were also rebuilt
  for a second program, so its cost is not once per machine either.
- **No abort at exit.** [A] narrowed the abort it had found: a Python process exits cleanly,
  because the binding closes the model, and a Rust program closes it when it drops it. The
  abort needs a model deliberately left open. What still aborts is llama.cpp, when cleanup is
  loaded and not closed, and that is the same whichever engine does speech.
- **One process with the cleanup model.** `wavo` shared a process with llama.cpp on Windows
  and on macOS, both running at once. This engine does too on macOS and Linux and not on
  Windows. The plan puts each in a worker anyway, to hand memory back and contain faults, and
  a single process holding `wavo`'s copy of the weights would be heavier than two holding this
  engine's.
- **A cargo-only build and a smaller binary** (4.7 to 7.8 MiB). Real, and still the reason to
  keep the seam neutral.
- **The Neural Engine** is the one part with no counterpart here: 47 MiB in the process, and
  speech that does not compete with cleanup for the GPU. It costs about 19 s of preparation
  per app, up to 1.3 GiB of disk, and the slowest accelerated answer after a pause. It is a
  reason to look at `wavo` again on a Mac, not to adopt it now.

**What would bring it back:** `wavo` mapping its weights, so that its private memory matched
this engine's, together with a file small enough for the slow-CPU rung; or evidence that many
of Cadent's users sit on a VNNI CPU with no GPU that works. Either would make the CPU lead
worth its cost. A fast Vulkan path on AMD and Intel would remove the vendor split.

On one maintainer against one maintainer: both are. This engine has 203 days, 331,031
downloads, sponsors and a 44,000-star app that depends on it; `wavo` has 80 days and 577
downloads, and reads model files this engine's project publishes.

## 8. Measured here: the commands

These are q's, and the fragments that read `/proc` are Linux-only. The Windows and macOS
commands and scripts, including the Windows check of which `ggml` DLL each library resolved,
are in the three bench notes. All on q (see the
top of this note), in a scratch `uv` environment on Python 3.12, outside the repository.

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
then six alternating timed runs. The script as run, less two diagnostic prints, invoked as
`python pair.py jfk.wav parakeet-tdt-0.6b-v2-Q8_0.gguf <onnx dir> 4`:

```python
import sys, time, wave
import numpy as np
import onnxruntime as ort
import onnx_asr
import transcribe_cpp as t

def wav(path):
    with wave.open(path) as w:
        return np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16).astype(np.float32) / 32768.0

pcm = wav(sys.argv[1]); gguf = sys.argv[2]; onnx_dir = sys.argv[3]; threads = int(sys.argv[4])
so = ort.SessionOptions(); so.intra_op_num_threads = threads
o = onnx_asr.load_model("nemo-parakeet-tdt-0.6b-v2", path=onnx_dir, quantization="int8",
                        providers=["CPUExecutionProvider"], sess_options=so)
m = t.Model(gguf, backend="cpu"); s = m.session(n_threads=threads)
o.recognize(pcm, sample_rate=16000); s.run(pcm)
a, b = [], []
for i in range(6):
    t0 = time.perf_counter(); ro = o.recognize(pcm, sample_rate=16000); a.append(time.perf_counter() - t0)
    t0 = time.perf_counter(); rg = s.run(pcm); b.append(time.perf_counter() - t0)
print("onnxruntime int8  min/median s:", round(min(a), 3), round(sorted(a)[len(a) // 2], 3))
print("transcribe.cpp Q8 min/median s:", round(min(b), 3), round(sorted(b)[len(b) // 2], 3))
print("ort text:", ro); print("tcpp text:", rg.text)
```

**Memory and the wider speed table** (§4): one process per configuration, reading
`/proc/self/smaps_rollup` (`Rss`, `Pss_Anon`, `Pss_File`) after import, after load and after
four runs. Models as above plus `handy-computer/parakeet-tdt_ctc-110m-gguf` and
`whisper-small.en-gguf` (Q8_0) and Parakeet v2 at Q4_K_M; `distil-small.en` through
`WhisperModel(..., device="cpu", compute_type="int8", cpu_threads=4)` with `beam_size=5,
vad_filter=True`, as `cadent/stt.py` calls it.

**The macOS bundle** (§6): `gh release download v0.7.0`, `7z x Cadent-0.7.0-arm64.dmg`, then
file sizes under `Cadent.app/Contents` summed by top-level name, with `zlib` level 6 over each
group.

**The pure-Rust engine on q** (§7), 2026-12-29: `wavo` 0.11.1 from crates.io, with [R]'s one
added line for the thread count, in a 30-line program that loads a GGUF on `Backend::Cpu`, runs
the clip once and then six timed times, and reads `/proc/self/smaps_rollup`. Built with
`cargo build --release --offline` inside `bwrap --unshare-net`, on rustc 1.100.0. The engine and
ONNX Runtime ran one process per row through the same Python as above, six timed runs after one
warm-up, at `n_threads` and `intra_op_num_threads` of 4 and 8. Three rounds, in rotation.

```sh
cargo tree --no-default-features --target x86_64-pc-windows-msvc -e normal,build --prefix none
WAVO_BENCH_THREADS=4 bench/target/release/wavo-bench parakeet-tdt-0.6b-v2-Q8_0.gguf jfk.wav 6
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

## 9. Recommendation, and what is still unmeasured

**Recommendation.** Adopt `transcribe.cpp` as Cadent's speech runtime, in place of the two it
has: Vulkan on
Windows and Linux, Metal on macOS, CPU beneath both, no CUDA build and no GPU support pack; the
all-Parakeet ladder of §7 with v2 at Q4_K_M as the default on every platform; in a worker
process that starts at launch, warms up once, unloads when idle and closes its model before it
exits. Do it in today's app first, ahead of any rewrite: it is the largest lever on memory and
size in any language, and on the two Windows GPUs measured it is also five to ten times faster
than today's Parakeet on DirectML (against today's default model on CUDA, 0.054 s against 0.073
s on the RTX 4090). It is not a small change, because on Windows the worker is required while `llama-cpp-python` is in
the same app.

Neither the macOS bench nor beast's re-run changed this recommendation. The first replaced the
project's figures with Cadent's own, halved the speed-up to expect on a Mac, and added two
things the worker has to do: start early, and close its model. The second widened the CPU gap
at equal threads on beast to 2.0 to 2.6 times without moving the engine's own times, so the
CPU default stays v2 at Q4_K_M on a modern CPU and the 110M model on a slow one; its Whisper
flip changes nothing, since no Whisper row is recommended; and it added one more thing for the
worker to do on Windows, opt out of throttling.

What now supports it:

- **Accuracy** (§4): the new default matches today's recommended model and the new fast row
  beats today's default, on Cadent's own set, on CPU, Vulkan and Metal.
- **Memory** (§4): a third of the private memory for the same model or less, on four machines.
- **Size** (§6): the runtimes it replaces are 47 to 48% of the app on both OSes measured.
- **GPU** (§3): 5 to 10 times faster than DirectML on an NVIDIA and an AMD GPU and faster than
  CUDA; 2.2 times faster than today's Parakeet on an M1 Max; nothing to download on either.
- **Load** (§3): under a second everywhere, against 5 s or more on DirectML today.
- **Reach** (§2): an official binding in every candidate language, and a glibc floor far under
  ADR 0011's.

What still stands against it: Parakeet v2 is slower on a CPU, by about twice at equal
threads, which on an old machine means the default has to be the smaller model (§4, §7); one maintainer (§1); and nothing has run on
Vulkan under Linux. On a Mac the speed case is modest against today's Parakeet; the larger
gains there are against today's default model, in memory and in the CPU left free.

The pure-Rust engine did not change it either, and that question is now closed for the plan.
`wavo` was measured on all four machines: it wins on an x86 CPU with VNNI and on the NVIDIA
GPU, loses on the Radeon, is level on Metal, and holds two to five times this engine's memory.
It is not shipped and not in the prototype; the seam stays neutral (§7).

For the host language and the UI, see `native-host-language.md`. This recommendation does not
wait on that one.

**The questions this note first left open.** "B", "M" and "A" are the three bench notes, "R"
the pure-Rust survey.

| # | Question | Status | Answer, or what is left |
|---|---|---|---|
| 1 | Is Metal faster than Cadent's CPU rungs on Cadent's own clips? | **Answered: yes** (A) | v2 0.129 s against 0.285 s (ONNX Runtime) and 0.865 s (`distil-small.en`) on an M1 Max; about half the speed the project publishes for an M4 Max. Left: another Apple chip, battery and Low Power Mode |
| 2 | Does ggml pay a first-length cost on a GPU, as DirectML does? | **Answered** (B, M, A) | None on Vulkan or Metal. One shader build: 2.7 to 4.2 s per machine at the first run on Vulkan, about 5 s per app at library start on Metal. Left: whether an app update, an engine upgrade or an OS or driver update pays it again |
| 3 | Do the engine's Metal and llama.cpp's Metal share a process? | **Answered: yes, taking turns** (A) | Both orders, full speed. Either library aborts if the process exits with its model open. Left: both generating at once |
| 4 | Does the engine share a Windows process with `llama-cpp-python`? | **Answered: no** (B) | Whichever loads second breaks. The worker is required for the Python step |
| 5 | Vulkan and CUDA against Cadent's GPU rungs | **Answered for two GPUs** (B, M) | On the 4090: Vulkan 0.055 to 0.060 s and engine CUDA 0.083 to 0.088 s in both runs; DirectML 0.52 s in the first run, 0.46 s in the re-run with throttling off and 0.94 s as is. Vulkan 0.044 s against 0.43 s on the Radeon. Left: an Intel GPU, an older or 4 GB NVIDIA card, a discrete AMD card, any GPU under Linux |
| 6 | Is Parakeet v2 slower than ONNX Runtime on a CPU, or was that q? | **Answered: slower** (B, M, A) | At equal threads, Q8_0: 2.0 to 2.6 times on beast with Windows' throttling off (1.3 to 2.3 in its first run, which was partly throttled), 2.0 to 3.4 on minibeast, 1.7 to 2.0 on the M1 Max. At Cadent's defaults: level or faster on beast for reasons that are beast's and Windows', slower on the M1 Max. Left: a mid-range CPU, and whether Windows throttles Cadent (below) |
| 7 | What does a GPU that fails at first inference do? | **Partly answered** (B) | Allocation failures raise at load or at `run()`; no fallback, no abort. Left: device loss and a driver reset; any failure on Metal |
| 8 | Does Parakeet phrase boosting rescue real misrecognitions? | **Open** | q is enough. Terms, clips that speak them, recall with and without `vocabulary=`, at boosts of 3.0 and 1.5 |
| 9 | Is the new ladder as accurate as today's rows on Cadent's set? | **Answered: yes** (B, A) | 2.78%, 2.96 to 3.04% and 4.35% against 2.78 to 2.96% and 6.26 to 6.52%, on CPU, Vulkan and Metal. Left: speech that is not clean and read; whether Q8_0's two or three fewer errors are real |
| 10 | Does a frozen build find and load the library? | **Open** | Any build machine, one per OS; `scripts/smoke_frozen.py` extended to load one GGUF from the worker |
| 11 | How long does a model take to load? | **Answered on Windows and macOS** (B, M, A) | Cold file, load plus a clip: 0.4 to 0.7 s for v2 on CPU and Vulkan, in both of beast's runs and throttled or not; 0.15 s on Metal; 0.2 s or less for 110M. DirectML: 4.7 s for one session, 6.6 to 7.0 s when throttled. Left: a slow disk; Linux |
| 12 | Is there a better engine for a Rust Cadent? | **Answered: not yet** (R, A, M, and q here) | `wavo`, pure Rust, same file and accuracy, on four machines: faster on a CPU with VNNI (1.8 to 3.9 times) and on the RTX 4090 (1.6 times); slower on the Radeon (1.3 to 2.0 times); level on Metal; 1.1 to 1.4 times faster on the other CPUs with ONNX Runtime ahead; two to five times the private memory. Dropped (§7) |
| 13 | Is Granite Speech 470M a better CPU model than Parakeet? | **Open** | 1.91% against 2.78% on 73 utterances, on another engine (R). Left: the same model through this engine, on real dictation and on a slow CPU |

**Still unmeasured, by machine,** so the next dispatch can be written from this table:

| Machine | What to measure | Why it matters |
|---|---|---|
| A Linux desktop with a GPU: one NVIDIA, one AMD or Intel | The §7 ladder on Vulkan against Cadent's CUDA rungs, the first-run shader cost, and whether a missing `libvulkan.so.1` degrades quietly | The largest gap left. Nothing has run on Vulkan under Linux, and ADR 0010's two pack editions are only retired if it works there |
| A mid-range CPU with no usable GPU, such as a 4 to 6 core laptop of 2019 to 2022 | v2 at Q4_K_M and the 110M model, at physical-core threads, on three clip lengths | Sets the line in §7 between the two default rungs. The only old-CPU numbers are q's, taken under load |
| A machine with an Intel GPU; one with an older or 4 GB NVIDIA card | Vulkan against that machine's CPU for v2 and 110M | Whether `auto` should take the GPU there at all |
| `agentx`, with Cadent installed | Cadent 0.7.0's own memory, idle CPU and cold launch; whether quitting it with cleanup loaded aborts | The macOS half of the baseline in `native-host-language.md`. Cadent was not installed there for the bench |
| `agentx`, with a frozen build | The shader cost in a real app bundle: at first launch, after an update that ships a new binary and signature, and after a macOS update. The engine and cleanup generating at once. Battery and Low Power Mode | The bench measured Python in a throwaway `.app` and an in-place replacement with the same binary; Cadent's updates change the binary |
| A Mac with 8 GB, or any Apple chip other than an M1 Max | v2 and the 110M model on Metal, with the system's wired memory read alongside | Metal holds about 0.8 GiB for v2 while in use. Sets the Recommended rule that replaces ADR 0003's 16 GB |
| q | Phrase boosting (question 8). The ladder's accuracy on speech that is not LibriSpeech, Q8_0 beside Q4_K_M. Granite 470M as a GGUF through this engine: accuracy on Cadent's set, and time beside the 110M Parakeet | q is enough for correctness, and is the slow CPU. The accuracy gate passed on 73 clean read utterances |
| Any Windows box with Cadent installed, and a hybrid Intel CPU for preference | **Whether Windows throttles Cadent itself.** Read the running app's power-throttling state (`GetProcessInformation`, or Task Manager's efficiency-mode mark), then time a dictation as shipped and again with the process opted out, after it has sat idle in the tray | Decides which column of §4 describes today's Cadent on Windows, and whether one call at start-up is owed whatever happens here |
| minibeast | The engine pinned to each die in turn, idle, with the per-chip CPU module forced to another tier | Why it takes twice as long on the second die. Throttling is ruled out as the cause; the rest of that machine's swing is explained |
| Only if `wavo` is looked at again | Its Vulkan path on Linux, where its fast kernels cover the RADV driver; an Intel GPU; a Mac pause of several minutes for both engines; the Neural Engine's first load after a macOS update | None of it bears on the plan as decided |
| Any Windows box | A frozen build with the worker (question 10); a forced device loss in the worker (question 7); whether llama.cpp's threads opt out of throttling as the engine's do; whether a second program pays this engine's Vulkan shader build again, as one did for `wavo` | The last unknowns of the Python step, and what a frozen Cadent's first launch costs |
