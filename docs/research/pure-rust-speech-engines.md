# Pure-Rust speech engines for Cadent (research, measured on beast 2026-12-29)

Is there a speech engine with no C or C++ inference library in it that could replace the
`transcribe-cpp` crate, or sit beside it? "The engine" below is `transcribe.cpp` 0.6.0, as in
[`transcribe-cpp-engine.md`](transcribe-cpp-engine.md) and
[`transcribe-cpp-bench-beast.md`](transcribe-cpp-bench-beast.md) ("the beast note").

**Pure Rust** means no ggml, ONNX Runtime, CTranslate2, libtorch or sherpa compiled or linked. Calls
into a GPU driver through wgpu, Metal or CUDA are allowed. A BLAS is allowed but named.

## Verdict

**Yes: [`wavo`](https://github.com/vladkens/wavo) 0.11.1 (MIT) beats the engine on speed on this
machine, and matches it on accuracy.** It reads the same Parakeet v2 Q8_0 GGUF and makes the same 32
errors on our 73 utterances (2.78%). On the CPU it takes 0.13 s for 11 s of speech at 8 threads,
against the engine's 0.44 s in the re-run. On Vulkan it takes 0.033 s for a
9 s clip, against 0.061 s.

**It is too young to be the only engine.** It is 80 days old, has 577 downloads, and one person
wrote 138 of its 146 commits. This note first recommended keeping `transcribe-cpp` as the default
with `wavo` behind the same seam as a second engine, to be looked at again once it had been measured
on macOS, Linux and AMD. Those measurements now exist, and they change the answer.

**Standing after four machines (added 2026-12-29).** `wavo` was run on q, a Linux machine with no
VNNI ([`transcribe-cpp-engine.md`](transcribe-cpp-engine.md) §7), on agentx, an M1 Max
([`transcribe-cpp-bench-agentx.md`](transcribe-cpp-bench-agentx.md)), and on minibeast, an AMD
laptop ([`transcribe-cpp-bench-minibeast.md`](transcribe-cpp-bench-minibeast.md)), on the last two
beside the engine and ONNX Runtime in the same sessions. Every `wavo` and engine row is the same
Parakeet v2 Q8_0 file and the same 32 errors in 1,150 words (31 on the Neural Engine).

| Machine and device | `wavo` | `transcribe.cpp`, same file | ONNX Runtime | Who wins, and by how much |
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

- **beast was the best case.** The CPU lead is one instruction, VNNI on x86 and the dot product on
  Arm: with that path off `wavo` is level with the engine or behind it. The GPU lead is one vendor:
  its fast Vulkan kernels cover NVIDIA, and on a Radeon under Windows it falls back to portable ones
  and loses.
- **It holds about twice the engine's private memory on every CPU and five times on Metal**, and on
  Metal does not give it back while idle.
- **`wavo` drops out of the plan.** It is not shipped, not made a CPU-only path and not carried in the
  prototype; the speech seam stays engine-neutral, which costs nothing. Using it only where it wins
  would mean choosing the engine by GPU vendor and CPU instruction set and keeping a second model
  file, for 0.03 s on an NVIDIA GPU and about 0.2 s on a VNNI CPU with no usable GPU. The reasoning
  is in `transcribe-cpp-engine.md` §7.
- **What would bring it back:** mapped weights and a file small enough for a slow CPU, or evidence
  that many users have a VNNI CPU and no working GPU. Its Neural Engine backend, at 47 MiB in the
  process, is the part worth watching on a Mac.

What each has that the other lacks, **on beast**:

| | `wavo` | `transcribe-cpp` |
|---|---|---|
| Speed, Parakeet v2 Q8_0, CPU | **2.4 to 3.4 times faster at 8 threads** | |
| Speed, Vulkan on the 4090 | **1.6 times faster at the median length**; about level on clips under 4 s | |
| Shares a process with `llama.cpp` | **Yes** (tested) | No, on Windows with `llama-cpp-python` |
| Added to a release binary | **7.5 MiB, Vulkan and DX12 included** | 3.9 MiB for the CPU alone; its prebuilt Vulkan library is 41 MiB more |
| C++ toolchain and CMake to build | **Not needed** | Needed |
| Smallest memory for good accuracy | 700 MiB private (v2 Q8_0) | **126 MiB** (Parakeet 110M, 4.35%, which `wavo` cannot load) |
| Quantisations | F32, F16, Q8_0 | **Also Q4_K_M** and others |
| Streaming | None | **Yes** |
| Windows' background throttling | Slowed about 2.5 times | **Exempts itself** |
| Record | 80 days, one main author, 577 downloads | **203 days on crates.io, 331,031 downloads** |

Two other engines pass the accuracy gate, each with a catch that rules it out as a replacement:

- **[`telmo`](https://github.com/mesa-hills-research/telmo) 0.5.2** runs Granite Speech 5.0 470M on
  the CPU with the best score here (**1.91%**), 33 to 35 MiB of private memory and no dependencies at
  all. It has no GPU backend, one author and one star.
- **[`fluid-speech-rs`](https://github.com/apiplant/fluid-speech-rs) 0.1.6** is the fastest thing measured on the 4090 (0.006 s for a
  9 s clip), but only through CUDA and cuBLAS. On the CPU it is slower than the engine and holds 2.4 GiB.

## 1. Survey

As of 2026-12-29. Downloads are crates.io totals. "Gate" asks whether it can run Parakeet v2, or
something about as accurate (v2 is 2.78% on our 73 utterances, Parakeet 110M 4.35%, Whisper small
6.09%).

### Engines that turn audio into text

| engine | speech models | backends | weights and size | last release; age; people | downloads | licence | gate |
|---|---|---|---|---|---|---|---|
| **[`wavo`](https://crates.io/crates/wavo)** 0.11.1 | Parakeet v2, v3 and Ultra, Whisper (all sizes), Moonshine, GigaAM, Cohere Transcribe 2, Qwen3-ASR | CPU, wgpu (Vulkan, Metal, DX12), Apple Neural Engine | GGUF F32, F16, Q8_0; v2 696 MiB | 2026-12-28; first 2026-10-10; 4 authors, 1 main | 577 | MIT | **passes, benched** |
| **[`telmo`](https://crates.io/crates/telmo)** 0.5.2 | Granite Speech 5.0 470M, Parakeet v3 | CPU | int8 455 MiB; q8_0 690 MiB | 2026-12-18; first 2026-10-30; 1 author | 748 | MIT or Apache-2.0 | **passes, benched** |
| **[`fluid-speech-rs`](https://crates.io/crates/fluid-speech-rs)** 0.1.6 | Fluid Speech Mini and Pro (English dictation, derived from Parakeet) | CPU, CUDA with cuBLAS; built on `candle` | Mini 312 MiB, Pro 2.5 GB | 2026-12-05; first 2026-10-14; 2 authors | 38 | Apache-2.0; model CC BY 4.0 | **passes, benched** |
| [`hearandspeak`](https://crates.io/crates/hearandspeak) 0.1.2 | Parakeet v3 | CPU | int8 | 2026-11-30; first 2026-11-20; 1 author | 28 | Apache-2.0 | probably; not run |
| [`phonon-rs`](https://crates.io/crates/phonon-rs) 0.1.3 | Phonon-2.5 (Parakeet v3 in five-value weights) | CPU, CUDA; on `candle` | 163 MB | 2026-10-02 (first as well) | 2,776 | Apache-2.0 | by its author's figure (4.26%); not run |
| [`fusor-ai-parakeet`](https://crates.io/crates/fusor-ai-parakeet) 0.1.2 | Parakeet Redux (v3 in ternary weights) | CPU, with no x86 SIMD kernels | 178 MB | 2026-10-21, its only release | 51 | MIT | not run: scalar code on this CPU |
| [`qwen-asr`](https://crates.io/crates/qwen-asr) 0.11.5 | Qwen3-ASR | CPU | not checked | 2026-11-28; first 2026-02-17 | 2,784 | MIT | not run |
| [`ffai-mercury`](https://crates.io/crates/ffai-mercury) 1.2.3 | Whisper | CPU | not checked | 2026-12-25; first 2026-07-27 | 967 | MIT or Apache-2.0 | Whisper small level |
| [`roest-whisper`](https://crates.io/crates/roest-whisper) 0.2.0 | Whisper | CPU, no dependencies | not checked | 2026-12-27; first 2026-12-22 | 900 | MIT | Whisper small level |
| [`whisper-candle-core`](https://crates.io/crates/whisper-candle-core) 0.1.2 | Whisper | `candle` | not checked | 2026-07-10 | 744 | MIT | Whisper small level |
| [`speech-to-text`](https://crates.io/crates/speech-to-text) 0.2.0 | Moonshine tiny and base, Whisper tiny.en and base.en | CPU, wgpu; on `burn` | not checked | 2026-11-26; first 2026-11-25 | 195 | MIT or Apache-2.0 | no: only small models |
| [Kyutai STT](https://github.com/kyutai-labs/delayed-streams-modeling) | its own 1B and 2.6B streaming models | `candle`: CPU, CUDA, Metal | 1.98 GB and 5.2 GB | not on crates.io as an engine | – | model CC BY 4.0 | not run: too large for a lean install |

Also seen and set aside: [`conmamba`](https://crates.io/crates/conmamba) (Ukrainian, Russian and
English on `burn`, 18 downloads), [`devl-candle`](https://crates.io/crates/devl-candle) (Whisper,
Qwen3-ASR and Nemotron, 23), [`any-speech-to-text`](https://crates.io/crates/any-speech-to-text)
(47), [`wxasr`](https://crates.io/crates/wxasr) (3, published eleven days ago),
[`franken_whisper`](https://crates.io/crates/franken_whisper) (non-standard licence).

### Frameworks that could host one

| framework | what it brings | release | downloads | speech |
|---|---|---|---|---|
| [`candle`](https://github.com/huggingface/candle) 0.11.1 | CPU, CUDA, Metal | 2026-10-31 | 14.8M | Whisper and Voxtral examples; no Parakeet |
| [`burn`](https://github.com/tracel-ai/burn) 0.23.0-pre.4 | CPU, wgpu, CUDA, and an ONNX importer that generates Rust | 2026-12-21 | 3.1M | no official speech model; `whisper-burn` is not on crates.io |
| [`tract`](https://github.com/sonos/tract) 0.22.7 | CPU, with Metal and CUDA crates | 2026-12-18 | 5.9M | Parakeet example, through its own export from NeMo in Python |
| [`rten`](https://github.com/robertknight/rten) 0.28.0 | CPU only; loads ONNX | 2026-11-08 | 3.3M | Whisper example; one maintainer |
| [`wonnx`](https://github.com/webonnx/wonnx) 0.5.1 | wgpu | 2023-09-30 | 19k | none; repository archived |

### Ruled out: bindings to C or C++

- `whisper-rs` 0.16.0: whisper.cpp.
- `ort` 2.0.0-rc.15: ONNX Runtime.
- `parakeet-rs` 0.5.0: ONNX Runtime, through `ort`.
- `sherpa-rs` 0.6.8 and `sherpa-onnx` 2.0.4: sherpa-onnx, on ONNX Runtime.
- `transcribe-rs` 0.3.12: bindings to several of the above.
- `qwen3-asr-rs`: libtorch or MLX.

### Is it really pure Rust?

Checked with `cargo tree` (normal and build dependencies) on the Windows and Linux targets for the three
benched engines. **None has `cc`, CMake, bindgen, `ring` or a BLAS in its CPU build.**

- `wavo` without default features: 92 crates in the tree, all Rust. Its `hub` feature (model
  downloads) and default `cli` feature add `ring`, which compiles some C. Leave both off.
- `telmo` without default features: no dependencies.
- `fluid-speech-rs`: 169 crates in the tree, all Rust on the CPU. **Its CUDA build calls cuBLAS and
  cuBLASLt** and compiles its own kernels with `nvcc`.

### Can a general framework load our Parakeet v2 ONNX files?

Tried on both int8 exports of Parakeet v2: **current** (`13288b36`) and **old** (`5ac8d5d6`).

| framework | preprocessor | encoder | decoder | verdict |
|---|---|---|---|---|
| `tract` 0.22.7 | fails: STFT, "Impossible to unify 2 with 3" | fails: current on "Parsing as TDim: `(((frames - 1)//2)) + 1`", old on Pad, "Wrong input number. Rules expect 3, node has 2" | fails: `Unimplemented(DynamicQuantizeLSTM)` | no |
| `burn-onnx` 0.23.0-pre.4 | imports (current); panics (old): "ArgType::Shape has no DType" | generates code for both; not compiled or run | fails: custom op `com.microsoft::DynamicQuantizeLSTM` | no |
| `rten` 0.28.0 | loads with its `fft` feature | loads | loads | **works on the current export: 2.78%**; the old one loads but returns empty text (cause not found) |

`rten` needed a decoding loop of about 30 lines, written for this bench. It is slower than ONNX
Runtime and needs 970 MiB, so it is a proof that the route exists rather than a candidate.

## 2. Bench

### Rig, and how far to trust it

Same machine, clips, models and accuracy set as the beast note: i9-13900KS (8 P-cores, 16 E-cores),
RTX 4090 with driver 621.14, Windows 11 26100. rustc 1.101.0 (MSVC). Each engine is a small DLL called
from the same Python harness that timed the others.

- **The machine restarted part-way through.** At 19:55 an installer unrelated to the bench asked for
  a planned restart. It was not a crash. CPU rows come from both sides of it, three
  processes per cell, and other programs used 6 to 41% of the CPU meanwhile.
- **Drift check, after the restart** (one process, 8 threads, throttling off). ONNX Runtime
  repeated its numbers (0.071 / 0.167 / 0.288 against 0.079 / 0.172 / 0.292). The engine ran 10 to 14%
  faster (0.147 / 0.385 / 0.644 against 0.163 / 0.443 / 0.747). faster-whisper moved 6% or less at 3.5 and
  19 s and not at all at 11 s.
- **The lead survives that.** Using post-restart rows only, `wavo` at 8 threads
  did 0.051 / 0.113 / 0.173, so 2.9 to 3.7 times faster than the engine and 1.4 to 1.7 times faster
  than ONNX Runtime.
- `fluid-speech-rs` was built for x86-64-v3 (AVX2). The others were built for plain x86-64
  and pick their SIMD code at run time.
- `wavo` has no thread setting. The 4 and 8 thread rows use a copy with one added line that reads the
  count from an environment variable. Its default rows are the published behaviour.

### Accuracy

73 utterances, 1,150 words, scored as in the beast note.

| engine and model | errors | WER |
|---|---|---|
| `telmo`, Granite Speech 5.0 470M int8, CPU | 22 | **1.91%** |
| **`wavo`, Parakeet v2 Q8_0, CPU and Vulkan** | 32 | **2.78%** |
| `rten`, Parakeet v2 int8, CPU | 32 | 2.78% |
| *`transcribe.cpp` and ONNX Runtime, Parakeet v2* | | *2.78%* |
| `telmo`, Parakeet v3 q8_0, CPU | 44 | 3.83% |
| `fluid-speech-rs`, Mini, CPU and CUDA | 45 | 3.91% |
| *`transcribe.cpp`, Parakeet 110M Q8_0* | | *4.35%* |
| `wavo`, `whisper-small.en` Q8_0, CPU and Vulkan | 70 | 6.09% |
| *`transcribe.cpp`, `whisper-small.en` Q8_0* | | *6.09%* |

`wavo` and the engine gave the same transcript, letter for letter, on 66 of 73 utterances on the CPU
and 72 of 73 on Vulkan. The gap between Granite and Parakeet v2 is ten words on one small set of read
speech. It is a reason to test Granite on real dictation, not proof that it is better.

### CPU latency

Seconds, as min / **median** / p95. "Throttling off" opts the process out of Windows' background
throttling; "as is" leaves it alone. Rows in italics are medians from the beast note's re-run.

**4 threads**

| | off: 3.5 s | 11.0 s | 19.1 s | as is: 3.5 s | 11.0 s | 19.1 s |
|---|---|---|---|---|---|---|
| `wavo`, v2 Q8_0 | 0.063 / **0.069** / 0.074 | 0.138 / **0.149** / 0.160 | 0.234 / **0.264** / 0.299 | 0.064 / **0.069** / 0.093 | 0.140 / **0.152** / 0.180 | 0.239 / **0.270** / 0.852 |
| `telmo`, Granite int8 | 0.100 / **0.115** / 0.123 | 0.303 / **0.328** / 0.351 | 0.520 / **0.569** / 0.610 | 0.103 / **0.111** / 0.123 | 0.308 / **0.338** / 0.808 | 0.530 / **1.37** / 1.42 |
| `telmo`, Parakeet v3 q8_0 | 0.127 / **0.134** / 0.142 | 0.359 / **0.386** / 0.409 | 0.616 / **0.693** / 0.729 | 0.126 / **0.137** / 0.154 | 0.362 / **0.397** / 1.00 | 0.641 / **1.69** / 1.76 |
| `fluid-speech-rs`, Mini | 0.255 / **0.321** / 0.353 | 0.628 / **0.758** / 0.804 | 1.11 / **1.29** / 1.37 | 0.262 / **0.324** / 0.426 | 0.667 / **1.52** / 1.56 | 1.17 / **2.66** / 2.82 |
| `rten`, v2 int8 | 0.150 / **0.168** / 0.182 | 0.327 / **0.365** / 0.423 | 0.578 / **0.658** / 0.780 | 0.161 / **0.173** / 0.195 | 0.338 / **0.361** / 0.374 | 0.597 / **1.70** / 1.83 |
| `wavo`, `whisper-small.en` Q8_0 | 0.828 / **0.924** / 1.01 | 0.933 / **1.05** / 1.10 | 1.22 / **1.36** / 1.56 | 0.853 / **1.08** / 2.47 | 0.963 / **2.73** / 2.80 | 1.24 / **3.32** / 3.43 |
| *`transcribe.cpp`, v2 Q8_0* | *0.185* | *0.538* | *0.949* | *0.185* | *0.538* | *0.949* |
| *ONNX Runtime, v2 int8* | *0.094* | *0.227* | *0.388* | *0.096* | *0.255* | *1.05* |
| *`transcribe.cpp`, `whisper-small.en` Q8_0* | *1.25* | *1.35* | *1.61* | *1.26* | *1.38* | *1.66* |
| *faster-whisper, `distil-small.en`* | *0.894* | *0.931* | *1.20* | *1.81* | *1.90* | *2.36* |

**8 threads**

| | off: 3.5 s | 11.0 s | 19.1 s | as is: 3.5 s | 11.0 s | 19.1 s |
|---|---|---|---|---|---|---|
| `wavo`, v2 Q8_0 | 0.048 / **0.067** / 0.073 | 0.108 / **0.131** / 0.162 | 0.170 / **0.219** / 0.253 | 0.047 / **0.064** / 0.078 | 0.100 / **0.121** / 0.159 | 0.171 / **0.223** / 0.522 |
| `telmo`, Granite int8 | 0.062 / **0.077** / 0.088 | 0.179 / **0.206** / 0.234 | 0.305 / **0.322** / 0.385 | 0.064 / **0.076** / 0.091 | 0.187 / **0.224** / 0.256 | 0.327 / **0.770** / 0.780 |
| `telmo`, Parakeet v3 q8_0 | 0.073 / **0.080** / 0.100 | 0.208 / **0.222** / 0.279 | 0.370 / **0.385** / 0.508 | 0.079 / **0.103** / 0.115 | 0.219 / **0.261** / 0.323 | 0.402 / **0.938** / 0.955 |
| `fluid-speech-rs`, Mini | 0.254 / **0.263** / 0.348 | 0.548 / **0.576** / 0.701 | 0.883 / **1.09** / 1.18 | 0.315 / **0.354** / 0.375 | 0.615 / **1.11** / 1.18 | 0.947 / **1.96** / 2.03 |
| `rten`, v2 int8 | 0.125 / **0.131** / 0.163 | 0.245 / **0.258** / 0.314 | 0.434 / **0.446** / 0.526 | 0.119 / **0.209** / 0.213 | 0.256 / **0.297** / 0.370 | 0.468 / **1.16** / 1.20 |
| `wavo`, `whisper-small.en` Q8_0 | 0.583 / **0.606** / 0.681 | 0.685 / **0.712** / 0.807 | 0.932 / **1.07** / 1.10 | 0.641 / **0.686** / 1.49 | 0.743 / **1.70** / 1.82 | 0.991 / **2.19** / 2.24 |
| *`transcribe.cpp`, v2 Q8_0* | *0.163* | *0.443* | *0.747* | *0.169* | *0.443* | *0.741* |
| *ONNX Runtime, v2 int8* | *0.079* | *0.172* | *0.292* | *0.086* | *0.346* | *0.725* |
| *`transcribe.cpp`, `whisper-small.en` Q8_0* | *0.999* | *1.08* | *1.34* | *0.965* | *1.09* | *1.39* |
| *faster-whisper, `distil-small.en`* | *0.847* | *0.876* | *1.14* | *1.19* | *1.31* | *1.65* |

**Default threads**

| | off: 3.5 s | 11.0 s | 19.1 s | as is: 3.5 s | 11.0 s | 19.1 s |
|---|---|---|---|---|---|---|
| `wavo`, v2 Q8_0 | 0.055 / **0.058** / 0.059 | 0.096 / **0.103** / 0.109 | 0.176 / **0.190** / 0.198 | 0.057 / **0.061** / 0.067 | 0.100 / **0.109** / 0.120 | 0.177 / **0.194** / 0.215 |
| `telmo`, Granite int8 | 0.053 / **0.055** / 0.066 | 0.147 / **0.152** / 0.180 | 0.236 / **0.241** / 0.282 | 0.054 / **0.061** / 0.065 | 0.153 / **0.160** / 0.164 | 0.248 / **0.261** / 0.494 |
| `telmo`, Parakeet v3 q8_0 | 0.070 / **0.072** / 0.091 | 0.179 / **0.184** / 0.216 | 0.306 / **0.315** / 0.356 | 0.072 / **0.080** / 0.084 | 0.184 / **0.196** / 0.202 | 0.314 / **0.351** / 0.675 |
| `fluid-speech-rs`, Mini | 0.238 / **0.252** / 0.283 | 0.555 / **0.595** / 0.643 | 0.921 / **0.955** / 1.07 | 0.249 / **0.271** / 0.287 | 0.595 / **1.01** / 1.25 | 0.959 / **1.82** / 1.98 |
| `rten`, v2 int8 | 0.191 / **0.199** / 0.204 | 0.331 / **0.348** / 0.365 | 0.504 / **0.522** / 0.561 | 0.192 / **0.198** / 0.202 | 0.330 / **0.340** / 0.349 | 0.510 / **0.989** / 1.06 |
| `wavo`, `whisper-small.en` Q8_0 | 0.553 / **0.568** / 0.582 | 0.669 / **0.689** / 0.759 | 0.954 / **1.06** / 1.10 | 0.561 / **0.585** / 0.623 | 0.663 / **1.15** / 1.17 | 0.947 / **1.53** / 1.57 |
| *`transcribe.cpp`, v2 Q8_0* | *0.165* | *0.442* | *0.774* | *0.159* | *0.443* | *0.749* |
| *ONNX Runtime, v2 int8* | *0.290* | *0.622* | *0.750* | *2.04* | *2.71* | *3.45* |
| *`transcribe.cpp`, `whisper-small.en` Q8_0* | *0.981* | *1.10* | *1.36* | *0.972* | *1.11* | *1.40* |
| *faster-whisper, `distil-small.en`* | *0.905* | *0.946* | *1.20* | *1.74* | *1.88* | *2.37* |

- **`wavo` is the fastest at Parakeet v2 in every cell**, ONNX Runtime included.
- **The engine's 110M model is about as fast** (0.047 / 0.124 / 0.217 at 8 threads), at 4.35% WER.
- **Throttled, `wavo` loses its lead on Whisper.** At 4 and 8 threads, as is, its 11 and 19 s medians
  are 1.6 to 2 times the engine's.
- **Defaults differ.** `wavo` and `telmo` are at their best on all 32 threads. ONNX Runtime is not.

### Windows' background throttling

**None of the pure-Rust engines opts out, and the engine does.** None of their sources calls the API.
Windows only throttled some of the runs, which is why "as is" has a wide spread, so each was also
forced into the throttled state (8 threads, one process, medians):

| | not throttled | forced | slower by |
|---|---|---|---|
| *`transcribe.cpp`, v2 Q8_0* | 0.148 / 0.548 / 0.727 | 0.139 / 0.408 / 0.721 | **not slowed** |
| `wavo`, v2 Q8_0 | 0.053 / 0.112 / 0.198 | 0.131 / 0.290 / 0.520 | 2.5 to 2.6 times |
| `telmo`, Granite | 0.065 / 0.197 / 0.349 | 0.151 / 0.448 / 0.759 | 2.2 to 2.3 times |
| `fluid-speech-rs`, Mini | 0.305 / 0.633 / 1.03 | 0.526 / 1.12 / 1.96 | 1.7 to 1.9 times |
| `rten`, v2 int8 | 0.151 / 0.281 / 0.471 | 0.293 / 0.643 / 1.17 | 1.9 to 2.5 times |
| *ONNX Runtime, v2 int8* | 0.077 / 0.163 / 0.297 | 0.193 / 0.420 / 0.692 | 2.3 to 2.6 times |

Even throttled, `wavo` on Parakeet is no slower than the engine. Cadent can lift the throttle for its own process
with one `SetProcessInformation` call, whatever the engine.

### GPU latency, RTX 4090

Eight clips of different lengths, 1.4 to 33.7 s, after one warm-up clip. Four processes per row (two
with throttling off, two as is); throttling made little difference. "First pass" is each length's first
run in the process, the number a dictation sees.

| | first pass, min / median / max | 3.5 s clip | 9.3 s | 19.1 s | 33.7 s | 9.3 s clip, 20 runs: min / median / p95 |
|---|---|---|---|---|---|---|
| **`wavo`, v2 Q8_0, Vulkan** | 0.024 / **0.036** / 0.061 | 0.026 | 0.033 | 0.042 | 0.056 | 0.032 / 0.033 / 0.034 |
| *`transcribe.cpp`, v2 Q8_0, Vulkan, same session* | 0.021 / **0.056** / 0.135 | 0.030 | 0.057 | 0.078 | 0.145 | 0.056 / 0.061 / 0.067 |
| `wavo`, `whisper-small.en` Q8_0, Vulkan | 0.021 / **0.053** / 0.157 | 0.030 | 0.047 | 0.086 | 0.177 | 0.044 / 0.048 / 0.049 |
| `fluid-speech-rs`, Mini, CUDA | 0.005 / **0.010** / 0.017 | 0.004 | 0.006 | 0.008 | 0.014 | 0.005 / 0.006 / 0.006 |

Medians over the four processes. From the beast note, the median length on the engine's CUDA build took
0.088 s, faster-whisper on CUDA 0.073 s and ONNX Runtime on DirectML 0.46 s.

- **DX12 fails.** Forced with `WGPU_BACKEND=dx12`, `wavo` stops at load on this card: "Device::create_compute_pipeline,
  label = 'conv_glu' … error X3663: thread sync operation found in varying flow". It picks Vulkan by
  itself, so this matters only on a PC with no Vulkan driver.
- **First run ever**, when the driver has no compiled shaders: `wavo` took 1.27 s to load, against
  about 0.3 s later. `fluid-speech-rs` on CUDA took 10.7 s, against 0.7 to 1.3 s. Each was seen once.
- `telmo` and `rten` have no GPU backend.

### Load and first run

A fresh process, then a 2.0 s clip. "Cold" evicts the model file from Windows' cache first; program files stay
warm. Median of three, seconds, load plus first run. `wavo` and the others use their default threads, the engine 8.

| | cold | warm |
|---|---|---|
| **`wavo`, v2 Q8_0, CPU** | **0.33** | 0.18 |
| *`transcribe.cpp`, v2 Q8_0, CPU* | 0.38 | 0.30 |
| **`wavo`, v2 Q8_0, Vulkan** | **0.48** | 0.31 |
| *`transcribe.cpp`, v2 Q8_0, Vulkan* | 1.14 (0.60 in the beast note) | 0.58 |
| `telmo`, Granite, CPU | 0.23 | 0.13 |
| `fluid-speech-rs`, Mini, CPU | 1.25 | 1.17 |
| `fluid-speech-rs`, Mini, CUDA | 0.94 | 0.83 |

The engine's Vulkan load came out slower here than in the beast note. Why was not looked into.

### Memory

After the CPU runs at 8 threads and the GPU runs above, in MiB, harness included.

| | resident private | committed private | working set | GPU memory added |
|---|---|---|---|---|
| `wavo`, v2 Q8_0, CPU | 700 | 702 | 710 | |
| *`transcribe.cpp`, v2 Q8_0, CPU* | **383** | **395** | 1,106 | |
| *`transcribe.cpp`, 110M Q8_0, CPU* | **126** | **139** | 285 | |
| `telmo`, Granite int8, CPU | **33** | **35** | 498 | |
| `telmo`, Parakeet v3 q8_0, CPU | 31 | 32 | 711 | |
| `fluid-speech-rs`, Mini, CPU | 2,432 | 2,444 | 2,436 | |
| `rten`, v2 int8, CPU | 968 | 973 | 980 | |
| *ONNX Runtime, v2 int8, CPU* | 1,171 | 2,030 | 1,195 | |
| `wavo`, `whisper-small.en` Q8_0, CPU | 312 | 316 | 324 | |
| **`wavo`, v2 Q8_0, Vulkan** | 129 to 133 | 1,119 to 1,179 | 179 to 184 | **about 957** |
| *`transcribe.cpp`, v2 Q8_0, Vulkan* | 179 to 211 | 2,049 to 3,791 | 227 to 258 | 1,612 to 3,514 |
| `wavo`, `whisper-small.en` Q8_0, Vulkan | 119 to 147 | 780 to 806 | 167 to 197 | 635 |
| `fluid-speech-rs`, Mini, CUDA | 590 | 2,823 to 2,825 | 683 to 684 | 2,032 |

`wavo` copies the model into its own memory. The engine and `telmo` map the file, so most of their
working set is file cache that Windows can take back. That makes `wavo` the heavier one at rest on
the CPU by private memory, and the lighter one by working set. The engine's GPU memory grew with clip
lengths up to 33.7 s; the beast note's 734 MiB was after shorter ones.

### Binary size and build time

A program that loads a model and transcribes a WAV file, built with `--release`, thin LTO, one codegen
unit and stripped. Sizes are over an empty program doing the same without an engine (142 KiB). Build times
are from an empty `target` with the crates already downloaded, one build each.

| | added to the binary | clean build | includes |
|---|---|---|---|
| **`wavo`** | **7.5 MiB** | 50 s | CPU, Vulkan, DX12 |
| `telmo` | 1.2 MiB | 19 s | CPU |
| `fluid-speech-rs` | 3.2 MiB | 64 s | CPU |
| *`transcribe-cpp` 0.6.0 crate* | 3.9 MiB | 99 s | CPU only; needs CMake and a C++ compiler |

The crate's `vulkan` feature was not built: it needs the Vulkan SDK's shader compiler, which is not
on beast. For scale, the `ggml-vulkan.dll` in the engine's Python wheel is 41 MiB.

**CPU features.** `wavo`, `telmo` and `rten` can ship as plain x86-64: they check for AVX2, FMA and newer
instructions at run time. The `transcribe-cpp` crate compiled for AVX2 by default, so a release that
must run on older CPUs has to change that. `fluid-speech-rs` was timed only when built for AVX2; the
plain build in this table runs, and its speed was not measured.

## 3. Beyond speed

### Can it share a process and a GPU with `llama.cpp`?

**Yes, by test, on Windows.** The engine could not share one with `llama-cpp-python`, because two
copies of ggml met. `wavo` has no ggml to clash.

- With `llama-cpp-2` 0.1.161, **both linked into one Rust program**: speech on Vulkan, `llama.cpp` on
  CUDA, same 4090. Speech first and cleanup first both worked. Then both ran at once from two
  threads, 50 times each, and every output matched its single-threaded one. `llama-cpp-2` with Vulkan was not
  built, for want of the Vulkan SDK.
- With `llama-cpp-python` 0.3.38, **both on Vulkan on the same 4090**, in one Python process:
  the same two orders and the same concurrent run, again with every output matching.
- **By reasoning, not test:** sharing a process does not protect one from the other. A crash or a lost GPU
  device in `llama.cpp` still takes the speech engine with it, so a worker may stay worthwhile for
  isolation. It is no longer *required* for the two to coexist.
- The cleanup model in these tests was a 15M-parameter toy. Memory pressure with a real one was not tested.

### Features Cadent uses

| | `wavo` | `telmo` | `fluid-speech-rs` |
|---|---|---|---|
| Vocabulary biasing | Yes, `Options::hotwords`, for Parakeet, GigaAM and Qwen3-ASR | Yes, `SpecialWords`, with spoken forms | No |
| Streaming | No; the roadmap says "only on request" | Yes, marked experimental | No: it re-transcribes |
| GPU failure | Returned as an error at load and at run; the model may stay unusable, so reload it | No GPU | Not examined |
| No usable GPU | `Backend::Auto` falls back to the CPU at load | – | Not examined |

Biasing was checked once. The long words each model had missed on the 73 utterances were given back as one
list: `wavo` recovered 4 of 14 misses and changed 1 of 62 other transcripts, `telmo` 7 of 11 and 0 of
63. That shows the feature works. It is the easiest possible list, so it says little about accuracy.

### Packaging (from the projects' documents, not tested)

- **Linux.** `wavo`'s own release needs glibc 2.28 or newer. Nothing is bundled: it opens the
  system's `libvulkan.so.1`, and without one it runs on the CPU. The glibc floor of a Cadent build is
  set by where Cadent is linked. `telmo`'s library has no dependencies to carry.
- **macOS.** `wavo` uses Metal, or the Neural Engine through Core ML, both part of the system. The Neural
  Engine path needs a one-time preparation step per model and works in 15 s windows. `telmo` is CPU only there.
- **Windows.** One binary, with no DLLs beside it. It needs a Vulkan driver for the GPU.

### Risks

- **Age and people.** All three benched engines first appeared in October 2026 and depend on one or two people.
  `wavo` has 66 stars and shipped 15 versions in 80 days, so expect API changes. Pin the version.
- **It follows the engine.** `wavo` names `transcribe.cpp` as its reference and reads the GGUF files that
  project publishes. That makes the two easy to swap, and means `wavo` depends on those files continuing.
- **It is used for dictation already.** Its author ships a push-to-talk desktop app built on it for all three systems.

## 4. What this means for Cadent

Rewritten on 2026-12-29, once `wavo` had been measured on three more machines (see the verdict).

1. **Keep `transcribe-cpp` as the engine.** It has streaming, the 126 MiB model, Q4 files, a mapped
   model that the OS can reclaim, and far more users.
2. **Keep the seam engine-neutral, and put nothing else behind it now.** For Parakeet and Whisper
   Q8_0 both engines load the same file, so the door stays open at no cost.
3. **Do not ship `wavo` or make `auto` choose it.** It wins on an x86 CPU with VNNI and on an NVIDIA
   GPU, loses on a Radeon, is level on Metal, and holds two to five times the memory.
4. **Measure Granite Speech 470M as a model, through `transcribe-cpp`**, which publishes it as a GGUF.
   It scored best here on one small set of read speech; `telmo` proves it runs well on a CPU.

## 5. Not measured

| question | status, or what would settle it |
|---|---|
| `wavo` on Metal and the Neural Engine | **Measured on agentx**: level with the engine on Metal with five times the footprint; the Neural Engine is fastest back to back and slowest after a pause |
| `wavo` on Linux, and on AMD through Vulkan | **Measured**: on q's CPU (no VNNI) 1.1 to 1.4 times faster than the engine and behind ONNX Runtime; on minibeast's Radeon 1.3 to 2.0 times slower than the engine. Vulkan under Linux is still open |
| A weaker or older CPU, and one without AVX2 | **Partly**: q has AVX2 and no VNNI. A CPU without AVX2 is open |
| Both at once with a real cleanup model | **Measured on agentx** with a 4B model on Metal: correct, each 1.6 to 2.1 times slower while the other runs. Near a GPU's memory limit is open |
| A lost GPU device while running | a machine where a driver reset is acceptable |
| The `transcribe-cpp` crate with Vulkan: size and build time | any machine with the Vulkan SDK. With Metal it adds 8.7 MiB (agentx) |
| Real dictation rather than read speech | Cadent's users' own recordings, with consent |
| Long sessions: leaks, many hours loaded | any |
| An idle beast | beast, with nothing else open |

## 6. Commands

Set up the scratch directory, the `venv` environment and the audio as in the beast note's
[Commands](transcribe-cpp-bench-beast.md#commands), which also has `qos.py`, `evict.py`, `fetch.py`
and `wer_prep.py`. Run in Git Bash from the scratch directory; `$REPO` is a Cadent checkout. Files
named below go where their heading says. `common.py` and `wer.py` here replace the beast note's: they add the Rust
engines and change nothing for the others. One timed process at a time.

```sh
# Rust, kept inside the scratch directory
export RUSTUP_HOME=$PWD/rust/rustup CARGO_HOME=$PWD/rust/cargo PATH=$PWD/rust/cargo/bin:$PATH
mkdir -p dl crates bench-rs logs
curl -fL -o dl/rustup-init.exe https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe
dl/rustup-init.exe -y --no-modify-path --profile minimal --default-toolchain 1.101.0

# crate sources; wavo-threads is wavo with the thread count readable from the environment
for c in wavo-0.11.1 telmo-0.5.2 fluid-speech-rs-0.1.6; do
  n=${c%-*}; curl -fL https://static.crates.io/crates/$n/$c.crate | tar xz -C crates; done
cp -r crates/wavo-0.11.1 crates/wavo-threads
sed -i '262a\    let n = std::env::var("WAVO_BENCH_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(n);' \
    crates/wavo-threads/src/cpu/mod.rs

# models beyond the beast note's
PY=venv/Scripts/python.exe
$PY scripts/fetch_rust.py
for p in "granite-speech-5.0-470m-turboctc granite-int8" "nv3/parakeet-tdt-0.6b-v3.q8_0.gguf v3-q8"; do set -- $p
  cargo run --release --manifest-path crates/telmo-0.5.2/Cargo.toml --example pack -- models/$1 models/$2.pack; done

bash scripts/mkcrates.sh                               # writes bench-rs/ from parts/

# the DLLs; the CUDA one needs nvcc, and cl.exe on PATH
for c in wavo-c telmo-c rten-c; do (cd bench-rs/$c && cargo build --release); done
(cd bench-rs/fluid-c && RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release)
(cd bench-rs/fluid-c && RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release --features cuda --target-dir target-cuda)

# accuracy (wer_prep.py first), then latency, throttling, GPU, load, biasing
$PY scripts/wer.py "$REPO" rust:wavo:cpu v2-q8         # rust:wavo:gpu; rust:telmo:cpu granite-int8; ...
bash scripts/rust_rounds.sh "high asis" > logs/r3.jsonl # three times; ragg.py makes the table
$PY scripts/ragg.py logs/r3.jsonl
QOS=eco $PY scripts/rerun.py wavo:v2-q8 8 4            # high, and the other engines
$PY scripts/rgpu.py wavo v2-q8 gpu                     # tcpp v2-q8 vulkan; fluidcuda mini cuda
$PY scripts/rloads.py wavo:v2-q8:cpu tcpp:v2-q8:cpu wavo:v2-q8:gpu tcpp:v2-q8:vulkan
WGPU_BACKEND=dx12 $PY scripts/smoke.py wavo v2-q8 gpu
$PY scripts/rbias.py

# size and build time: size-base, size-wavo, size-telmo, size-fluid, size-tcpp
cd bench-rs/size-wavo && cargo fetch && rm -rf target && time cargo build --release && ls -l target/release/*.exe; cd ../..

# one process with llama.cpp
uv venv --python 3.12.11 venv-llama
uv pip install --python venv-llama/Scripts/python.exe numpy psutil llama-cpp-python==0.3.38 \
    libclang==18.1.1 --only-binary llama-cpp-python --index-strategy unsafe-best-match \
    --extra-index-url https://abetlen.github.io/llama-cpp-python/whl/vulkan
venv-llama/Scripts/python.exe scripts/rcoexist.py ala -1    # and lal
cmd //c "scripts\\build_coexist.bat"                         # llama-cpp-2 with CUDA, from Ninja
bench-rs/coexist/target/release/coexist.exe ala audio/jfk.wav \
    models/parakeet-tdt-0.6b-v2-gguf/parakeet-tdt-0.6b-v2-Q8_0.gguf \
    models/models/tinyllamas/stories15M-q4_0.gguf 99         # and lal; needs CUDA's bin on PATH

# the ONNX import attempts
(cd bench-rs/onnx && cargo run --release -- ../../models/parakeet-tdt-0.6b-v2-onnx)   # ../../models/parakeet-old
(cd bench-rs/burnimp && cargo run --release -- ../../models/parakeet-tdt-0.6b-v2-onnx/encoder-model.int8.onnx out)
```

### Files

**`scripts/common.py`**

```python
import json, statistics as st, subprocess, time, wave
from pathlib import Path
import numpy as np, psutil, os
from qos import set_qos
set_qos(os.environ.get("QOS", "asis"))
ROOT = Path(__file__).resolve().parent.parent
M = ROOT / "models"
GGUF = {"v2-q8": M/"parakeet-tdt-0.6b-v2-gguf/parakeet-tdt-0.6b-v2-Q8_0.gguf",
        "v2-q4": M/"parakeet-tdt-0.6b-v2-gguf/parakeet-tdt-0.6b-v2-Q4_K_M.gguf",
        "110m-q8": M/"parakeet-tdt_ctc-110m-gguf/parakeet-tdt_ctc-110m-Q8_0.gguf",
        "whisper-small.en-q8": M/"whisper-small.en-gguf/whisper-small.en-Q8_0.gguf"}

ONNX, FW = M/os.environ.get("ONNX_DIR","parakeet-tdt-0.6b-v2-onnx"), M/"faster-distil-whisper-small.en"

def wav(p):
    with wave.open(str(p), "rb") as w:
        assert w.getframerate() == 16000 and w.getnchannels() == 1
        return np.frombuffer(w.readframes(w.getnframes()), np.int16).astype(np.float32) / 32768
def clips(names):
    return {n: wav(ROOT/"audio"/f"{n}.wav") for n in names}
def ort_v2(provider="CPUExecutionProvider", threads=None):
    import onnx_asr, onnxruntime as ort
    so = ort.SessionOptions()
    if threads: so.intra_op_num_threads = threads
    m = onnx_asr.load_model("nemo-parakeet-tdt-0.6b-v2", path=str(ONNX), quantization="int8",
                            providers=[provider], sess_options=so)
    return m, lambda a: m.recognize(a, sample_rate=16000).strip()
def engine(key, backend, threads=4):
    import transcribe_cpp as t
    m = t.Model(str(GGUF[key]), backend=backend); s = m.session(n_threads=threads)
    return (m, s), lambda a: s.run(a, language="en").text.strip()
def fw(device="cpu", threads=0):
    from faster_whisper import WhisperModel
    m = WhisperModel(str(FW), device=device, compute_type="int8" if device == "cpu" else "float16", cpu_threads=threads)
    def run(a):
        seg, _ = m.transcribe(a, language="en", vad_filter=True, beam_size=5)
        return " ".join(s.text.strip() for s in seg).strip()
    return m, run
def timed(f, a):
    t = time.perf_counter(); x = f(a); return time.perf_counter() - t, x
def mem():
    i = psutil.Process().memory_full_info()
    return {k: round(getattr(i, k)/2**20) for k in ("rss", "uss", "private")}
def load_now():
    return psutil.cpu_percent(1.0)
def stats(xs): return round(min(xs), 3), round(st.median(xs), 3)
RUST = {"wavo": ("wavo-c/target", {"v2-q8": GGUF["v2-q8"], "110m-q8": GGUF["110m-q8"], "whisper-small.en-q8": GGUF["whisper-small.en-q8"], "v2-q4": GGUF["v2-q4"]}),
        "telmo": ("telmo-c/target", {"granite-int8": M/"granite-int8.pack", "v3-q8": M/"v3-q8.pack", "v2-q8": M/"v2-q8.pack"}),
        "fluid": ("fluid-c/target", {"mini": M/"fluid-speech-mini-safetensors"}), "rten": ("rten-c/target", {"v2-int8": M/"parakeet-tdt-0.6b-v2-onnx", "v2-int8-old": M/"parakeet-old"}), "fluidcuda": ("fluid-c/target-cuda", {"mini": M/"fluid-speech-mini-safetensors"})}
def rust(lib, model, kind="cpu", threads=0):
    import ctypes as C
    folder, models = RUST[lib]; name = "fluid" if lib.startswith("fluid") else lib
    if lib == "fluidcuda": os.add_dll_directory(os.environ.get("CUDA_BIN", r"C:\Program Files\NVIDIA GPU Computing Toolkit\CUDA\v13.2\bin\x64"))
    d = C.CDLL(str(ROOT/"bench-rs"/folder/f"release/{name}_c.dll"))
    d.engine_load.restype = d.engine_run.restype = C.c_int64
    d.engine_load.argtypes = [C.c_char_p, C.c_char_p, C.c_size_t, C.POINTER(C.c_void_p), C.c_char_p, C.c_size_t]
    d.engine_run.argtypes = [C.c_void_p, C.c_void_p, C.c_size_t, C.c_char_p, C.c_char_p, C.c_size_t]
    h, buf = C.c_void_p(), C.create_string_buffer(1 << 16)
    def text(n):
        s = buf.raw[:abs(n)].decode("utf-8", "replace")
        if n < 0: raise RuntimeError(s)
        return s
    info = text(d.engine_load(str(models[model]).encode(), kind.encode(), threads, C.byref(h), buf, len(buf)))
    def run(a, words=""):
        a = np.ascontiguousarray(a, np.float32); return text(d.engine_run(h, a.ctypes.data, len(a), words.encode(), buf, len(buf))).strip()
    return (info, None), run
```

**`scripts/fetch_rust.py`**

```python
from huggingface_hub import snapshot_download
JOBS = [("ibm-granite/granite-speech-5.0-470m-turboctc", "1dd23f46f6d4e6eae2531982ba2e33220086dd97", ["config.json", "tokenizer.json", "model.safetensors"], None),
        ("apiplant/fluid-speech-mini-safetensors", "063ca110e3642e9355f313e0a51030d04874de26", ["*.json", "*.safetensors", "LICENSE", "NOTICE"], None),
        ("nvidia/parakeet-tdt-0.6b-v3", "541d1f99c6b0c3cd0b11a95167540bb8edefd82b", ["*q8_0.gguf", "tokenizer.json", "config.json"], "nv3")]
for repo, rev, pat, folder in JOBS: print(snapshot_download(repo, revision=rev, allow_patterns=pat, local_dir="models/" + (folder or repo.split("/")[1])))
```

**`scripts/mkcrates.sh`**

```sh
P=${1:-parts}; B=${2:-bench-rs}
REL='[workspace]
[profile.release]
lto = "thin"
codegen-units = 1'
crate() { mkdir -p $B/$1/src; printf '[package]\nname = "%s"\nversion = "0.0.0"\nedition = "2021"\n%b[dependencies]\n%b\n%s\n' "$1" "$2" "$3" "$REL" > $B/$1/Cargo.toml; }
dll() { crate $1-c '[lib]\ncrate-type = ["cdylib"]\n' "$2"; cat $P/shim.rs $P/$1.rs > $B/$1-c/src/lib.rs; }
dll wavo 'wavo = { path = "../../crates/wavo-threads", default-features = false }\n'
dll telmo 'telmo = { path = "../../crates/telmo-0.5.2", default-features = false }\n'
dll fluid 'fluid-speech-rs = { path = "../../crates/fluid-speech-rs-0.1.6", default-features = false }\n[features]\ncuda = ["fluid-speech-rs/cuda"]\n'
dll rten 'rten = { version = "=0.28.0", features = ["onnx_format", "fft"] }\nrten-tensor = "=0.28.0"\n'
size() { crate size-$1 '' "$2"; echo 'strip = true' >> $B/size-$1/Cargo.toml
cat > $B/size-$1/src/main.rs <<R
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b = std::fs::read(&a[2]).unwrap();
    let pcm: Vec<f32> = b[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
    println!("{}", $3);
}
R
}
size base '' '(&a[1], pcm.len()).1'
size wavo 'wavo = { version = "=0.11.1", default-features = false }\n' 'wavo::Model::load(&a[1]).unwrap().transcribe(&pcm).unwrap().text'
size telmo 'telmo = { version = "=0.5.2", default-features = false }\n' 'telmo::Model::load(a[1].as_ref(), &Default::default()).unwrap().transcribe(&pcm).unwrap().text'
size fluid 'fluid-speech-rs = { version = "=0.1.6", default-features = false }\n' 'fluid_speech::Engine::open(Some(a[1].clone().into()), fluid_speech::DeviceArg::Cpu, &Default::default()).unwrap().transcribe(&pcm).unwrap().text'
size tcpp 'transcribe-cpp = { version = "=0.6.0", default-features = false }\n' 'transcribe_cpp::Model::load(&a[1]).unwrap().session().unwrap().run(&pcm, &Default::default()).unwrap().text'
crate coexist '' 'wavo = { version = "=0.11.1", default-features = false }\nllama-cpp-2 = { version = "=0.1.161", default-features = false }\n[features]\ncuda = ["llama-cpp-2/cuda"]\n'
cp $P/coexist.rs $B/coexist/src/main.rs
crate onnx '' 'tract-onnx = "=0.22.7"\nrten = { version = "=0.28.0", features = ["onnx_format"] }\nanyhow = "1"\n'
cp $P/onnx.rs $B/onnx/src/main.rs
crate burnimp '' 'burn-onnx = "=0.23.0-pre.4"\n'
cat > $B/burnimp/src/main.rs <<'R'
fn main() { let a: Vec<String> = std::env::args().collect();
    burn_onnx::ModelGen::new().input(&a[1]).out_dir(&a[2]).run_from_cli(); println!("OK {}", a[1]); }
R
```

**`parts/shim.rs`**

```rust
use std::ffi::{c_char, CStr};
fn cstr<'a>(p: *const c_char) -> &'a str { unsafe { CStr::from_ptr(p) }.to_str().unwrap() }
fn put(s: &str, out: *mut u8, cap: usize) -> i64 { let n = s.len().min(cap); unsafe { std::ptr::copy_nonoverlapping(s.as_ptr(), out, n) }; n as i64 }
type Res<T> = Result<T, Box<dyn std::error::Error>>;
fn guard(out: *mut u8, cap: usize, f: impl FnOnce() -> Res<String>) -> i64 {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(Ok(s)) => put(&s, out, cap), Ok(Err(e)) => -put(&format!("error: {e}"), out, cap), Err(_) => -put("panic", out, cap) }
}
#[no_mangle] pub extern "C" fn engine_load(path: *const c_char, kind: *const c_char, threads: usize, slot: *mut *mut Handle, out: *mut u8, cap: usize) -> i64 {
    guard(out, cap, || { let (h, info) = load(cstr(path), cstr(kind), threads)?; unsafe { *slot = Box::into_raw(Box::new(h)) }; Ok(info) })
}
#[no_mangle] pub extern "C" fn engine_run(h: *mut Handle, pcm: *const f32, n: usize, words: *const c_char, out: *mut u8, cap: usize) -> i64 {
    guard(out, cap, || run(unsafe { &*h }, unsafe { std::slice::from_raw_parts(pcm, n) }, cstr(words)))
}
#[no_mangle] pub extern "C" fn engine_free(h: *mut Handle) { drop(unsafe { Box::from_raw(h) }) }
```

**`parts/wavo.rs`**

```rust
type Handle = wavo::Model;
fn load(p: &str, kind: &str, threads: usize) -> Res<(Handle, String)> {
    if threads > 0 { std::env::set_var("WAVO_BENCH_THREADS", threads.to_string()); }
    let m = wavo::Model::load_with(p, if kind == "cpu" { wavo::Backend::Cpu } else { wavo::Backend::Gpu })?;
    let d = format!("{:?}", m.device()); Ok((m, d))
}
fn run(m: &Handle, pcm: &[f32], words: &str) -> Res<String> {
    let mut o = wavo::Options::default(); o.hotwords = words.split(',').filter(|w| !w.is_empty()).map(Into::into).collect();
    Ok(m.transcribe_with(pcm, &o)?.text)
}
```

**`parts/telmo.rs`**

```rust
type Handle = telmo::Model;
fn load(p: &str, _kind: &str, threads: usize) -> Res<(Handle, String)> {
    let mut o = telmo::Options::default(); if threads > 0 { o.threads = threads; } o.precision = telmo::Precision::Q8_0;
    let m = telmo::Model::load(p.as_ref(), &o)?;
    let d = format!("{} {:?} {} threads {:?}", m.name(), m.isa(), m.threads(), m.precision()); Ok((m, d))
}
fn run(m: &Handle, pcm: &[f32], words: &str) -> Res<String> {
    if words.is_empty() { return Ok(m.transcribe(pcm)?.text); }
    let mut w = telmo::SpecialWords::new(); for x in words.split(',') { w.add(x)?; }
    Ok(m.transcribe_biased(pcm, &w)?.text)
}
```

**`parts/fluid.rs`**

```rust
type Handle = fluid_speech::Engine;
fn load(p: &str, kind: &str, threads: usize) -> Res<(Handle, String)> {
    let n = fluid_speech::init_threads((threads > 0).then_some(threads));
    let d = if kind == "cpu" { fluid_speech::DeviceArg::Cpu } else { fluid_speech::DeviceArg::Cuda };
    let e = fluid_speech::Engine::open(Some(p.into()), d, &Default::default())?;
    let i = format!("{:?} {n} threads", e.device); Ok((e, i))
}
fn run(m: &Handle, pcm: &[f32], _words: &str) -> Res<String> { Ok(m.transcribe(pcm)?.text) }
```

**`parts/rten.rs`**

```rust
use rten::{Model, NodeId, RunOptions, ThreadPool, Value, ValueOrView};
use rten_tensor::{prelude::*, NdTensor};
use std::sync::Arc;
pub struct Handle { pre: Model, enc: Model, dec: Model, vocab: Vec<String>, pool: Option<Arc<ThreadPool>> }
fn load(p: &str, _k: &str, threads: usize) -> Res<(Handle, String)> {
    let m = |f: &str| Model::load_file(format!("{p}/{f}"));
    let vocab = std::fs::read_to_string(format!("{p}/vocab.txt"))?.lines().map(|l| l.rsplit_once(' ').unwrap().0.to_string()).collect();
    let pool = (threads > 0).then(|| Arc::new(ThreadPool::with_num_threads(threads)));
    Ok((Handle { pre: m("nemo128.onnx")?, enc: m("encoder-model.int8.onnx")?, dec: m("decoder_joint-model.int8.onnx")?, vocab, pool }, format!("rten {threads} threads")))
}
impl Handle {
    fn go(&self, m: &Model, i: Vec<(&str, ValueOrView)>, o: &[&str]) -> Res<Vec<Value>> {
        let i: Vec<(NodeId, ValueOrView)> = i.into_iter().map(|(n, v)| Ok((m.node_id(n)?, v))).collect::<Res<_>>()?;
        let o: Vec<NodeId> = o.iter().map(|n| Ok(m.node_id(n)?)).collect::<Res<_>>()?;
        Ok(m.run(i, &o, Some(RunOptions::default().with_thread_pool(self.pool.clone())))?)
    }
}
fn run(h: &Handle, pcm: &[f32], _w: &str) -> Res<String> {
    let wav = NdTensor::from_data([1, pcm.len()], pcm.to_vec()); let len = NdTensor::from([pcm.len() as i32]);
    let mut f = h.go(&h.pre, vec![("waveforms", wav.view().into()), ("waveforms_lens", len.view().into())], &["features", "features_lens"])?;
    let fl = f.pop().unwrap(); let fe = f.pop().unwrap();
    let mut e = h.go(&h.enc, vec![("audio_signal", fe.into()), ("length", fl.into())], &["outputs", "encoded_lengths"])?;
    let el: NdTensor<i32, 1> = e.pop().unwrap().try_into()?; let en: NdTensor<f32, 3> = e.pop().unwrap().try_into()?;
    let (mut s1, mut s2) = (NdTensor::<f32, 3>::zeros([2, 1, 640]), NdTensor::<f32, 3>::zeros([2, 1, 640]));
    let blank = h.vocab.len() - 1; let (mut t, mut emitted, mut last, mut text) = (0usize, 0, blank, String::new());
    let end = (el[[0]] as usize).min(en.size(2));
    while t < end {
        let frame = NdTensor::from_data([1, en.size(1), 1], (0..en.size(1)).map(|d| en[[0, d, t]]).collect::<Vec<_>>());
        let (tg, tl) = (NdTensor::from_data([1, 1], vec![last as i32]), NdTensor::from([1i32]));
        let mut o = h.go(&h.dec, vec![("encoder_outputs", frame.view().into()), ("targets", tg.view().into()), ("target_length", tl.view().into()), ("input_states_1", s1.view().into()), ("input_states_2", s2.view().into())], &["outputs", "output_states_1", "output_states_2"])?;
        let n2: NdTensor<f32, 3> = o.pop().unwrap().try_into()?; let n1: NdTensor<f32, 3> = o.pop().unwrap().try_into()?; let l: NdTensor<f32, 4> = o.pop().unwrap().try_into()?;
        let l: Vec<f32> = l.iter().copied().collect(); let am = |x: &[f32]| (0..x.len()).fold(0, |b, i| if x[i] > x[b] { i } else { b });
        let (tok, step) = (am(&l[..=blank]), am(&l[blank + 1..]));
        if tok != blank { s1 = n1; s2 = n2; last = tok; text += &h.vocab[tok].replace('\u{2581}', " "); emitted += 1; }
        if step > 0 { t += step; emitted = 0 } else if tok == blank || emitted == 10 { t += 1; emitted = 0 }
    }
    Ok(text)
}
```

**`parts/coexist.rs`**

```rust
use llama_cpp_2::{context::params::LlamaContextParams, llama_backend::LlamaBackend, llama_batch::LlamaBatch,
    model::{params::LlamaModelParams, LlamaModel}, sampling::LlamaSampler};
use std::time::Instant;
fn wav(p: &str) -> Vec<f32> {
    std::fs::read(p).unwrap()[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect()
}
fn llm(b: &LlamaBackend, m: &LlamaModel, n: i32) -> String {
    let mut ctx = m.new_context(b, LlamaContextParams::default().with_n_ctx(std::num::NonZeroU32::new(256))).unwrap();
    let toks = m.vocab().tokenize(b"Once upon a time", true, false);
    let mut batch = LlamaBatch::new(256, 1);
    for (i, t) in toks.iter().enumerate() { batch.add(*t, i as i32, &[0], i + 1 == toks.len()).unwrap(); }
    ctx.decode(&mut batch).unwrap();
    let (mut s, mut out) = (LlamaSampler::greedy(), vec![]);
    for i in 0..n {
        let t = s.sample(&ctx, -1); out.push(t.0);
        batch.clear(); batch.add(t, toks.len() as i32 + i, &[0], true).unwrap(); ctx.decode(&mut batch).unwrap();
    }
    format!("{out:?}")
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (order, wav_path, asr_path, llm_path, layers) = (&a[1], &a[2], &a[3], &a[4], a[5].parse::<u32>().unwrap());
    let pcm = wav(wav_path);
    let (mut asr, mut lm): (Option<wavo::Model>, Option<(LlamaBackend, LlamaModel)>) = (None, None);
    for step in order.chars() {
        let t = Instant::now();
        if step == 'a' {
            let m = asr.get_or_insert_with(|| wavo::Model::load_with(asr_path, wavo::Backend::Gpu).unwrap());
            println!("asr {:?} {:?} {}", t.elapsed(), m.device(), m.transcribe(&pcm).unwrap().text);
        } else {
            let (b, m) = lm.get_or_insert_with(|| { let mut b = LlamaBackend::init().unwrap(); b.void_logs();
                let m = LlamaModel::load_from_file(&b, llm_path, &LlamaModelParams::default().with_n_gpu_layers(layers)).unwrap(); (b, m) });
            println!("llm {:?} offload {} {}", t.elapsed(), b.supports_gpu_offload(), llm(b, m, 12));
        }
    }
    let (asr, (b, m)) = (asr.unwrap(), lm.unwrap());
    let (want_a, want_l) = (asr.transcribe(&pcm).unwrap().text, llm(&b, &m, 100));
    std::thread::scope(|s| {
        let x = s.spawn(|| (0..50).filter(|_| asr.transcribe(&pcm).unwrap().text == want_a).count());
        let y = s.spawn(|| (0..50).filter(|_| llm(&b, &m, 100) == want_l).count());
        println!("both at once: asr {}/50 same, llm {}/50 same", x.join().unwrap(), y.join().unwrap());
    });
}
```

**`parts/onnx.rs`**

```rust
use tract_onnx::prelude::*;
fn chain(e: anyhow::Error) -> String { e.chain().map(|c| c.to_string()).collect::<Vec<_>>().join(" <- ") }
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    for f in ["nemo128.onnx", "encoder-model.int8.onnx", "decoder_joint-model.int8.onnx"] {
        let p = format!("{dir}/{f}");
        let t = std::time::Instant::now();
        let r = std::panic::catch_unwind(|| -> TractResult<String> {
            let m = tract_onnx::onnx().model_for_path(&p)?; let n = m.nodes().len();
            let m = m.into_typed().map_err(|e| e.context(format!("parsed {n} nodes, typing failed")))?;
            let m = m.into_optimized().map_err(|e| e.context("typed, optimising failed"))?; m.into_runnable()?; Ok(format!("runnable, {n} nodes")) });
        println!("tract {f}: {} ({:.1}s)", match r { Ok(Ok(s)) => s, Ok(Err(e)) => format!("ERR {}", chain(e)), Err(_) => "PANIC".into() }, t.elapsed().as_secs_f32());
        let t = std::time::Instant::now();
        println!("rten  {f}: {} ({:.1}s)", match rten::Model::load_file(&p) { Ok(m) => format!("loaded; inputs {:?}", m.input_ids().iter().map(|&i| m.node_info(i).and_then(|n| n.name().map(String::from))).collect::<Vec<_>>()), Err(e) => format!("ERR {e}") }, t.elapsed().as_secs_f32());
    }
}
```

**`scripts/smoke.py`**

```python
import sys
from common import *
lib, model, kind = sys.argv[1:4]
try:
    t = time.perf_counter(); (i, _), f = rust(lib, model, kind); l = time.perf_counter() - t
    for n in ("jfk", "03"):
        d, x = timed(f, wav(ROOT/"audio"/f"{n}.wav")); print(f"{lib} {model} {kind} load {l:.2f} run {d:.3f} {x[:100]!r}")
    print("  ", i[:200])
except Exception as e: print(lib, model, kind, "FAILED", str(e)[:300])
```

**`scripts/wer.py`**

```python
import sys, os, pickle
sys.path.insert(0, sys.argv[1] + "/scripts")
import bench_parakeet as b
from common import *
kind, name = sys.argv[2], sys.argv[3]
if kind == "fw-cuda": os.environ["PATH"] = sys.argv[4] + os.pathsep + os.environ["PATH"]
o, f = rust(kind.split(":")[1], name, kind.split(":")[2], 4) if kind.startswith("rust:") else {"ort-cpu": lambda: ort_v2(threads=4), "ort-dml": lambda: ort_v2("DmlExecutionProvider"),
        "fw-cpu": lambda: fw("cpu", 4), "fw-cuda": lambda: fw("cuda")}.get(kind, lambda: engine(name, kind, 4))()
S = pickle.load(open("audio/wer.pkl", "rb")); e = w = 0; hyps = []; el = 0
for a, r in S:
    d, h = timed(f, a); el += d; ref = b.normalize(r); hyps.append(h)
    e += b.edits(ref, b.normalize(h)); w += len(ref)
json.dump(hyps, open(f"logs/hyp-{kind.replace(chr(58), chr(95))}-{name}-{ONNX.name if 'ort' in kind else ''}.json", "w"))
print(f"WER {kind} {name} {ONNX.name if 'ort' in kind else ''}: n={len(S)} audio {sum(len(a) for a,_ in S)/16000:.0f}s edits {e}/{w} = {100*e/w:.2f}% took {el:.1f}s", flush=True)
```

**`scripts/rerun.py`**

```python
import sys, json
from common import *
name, threads, reps = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
cl = clips(["03", "jfk", "06"])
def busy():
    c = psutil.cpu_times(); p = psutil.Process().cpu_times()
    return sum(c) - c.idle - getattr(c, "interrupt", 0) - getattr(c, "dpc", 0), p.user + p.system, time.perf_counter()
t = time.perf_counter()
o, f = rust(*name.split(":")[:2], (name.split(":") + ["cpu"])[2], threads) if ":" in name else (ort_v2(threads=threads) if name == "ort-v2-int8" else fw("cpu", threads) if name.startswith("fw") else engine(name, "cpu", threads))
load = time.perf_counter() - t
f(cl["03"]); b0 = busy(); s = {}
for c, a in cl.items(): s[c] = [round(timed(f, a)[0], 4) for _ in range(reps)]
b1 = busy(); wall = b1[2] - b0[2]
print(json.dumps(dict(qos=os.environ.get("QOS", "asis"), name=name + ("-old" if "old" in ONNX.name and "ort" in name else ""), threads=threads, load=round(load, 2), s=s, mem=mem(),
    others_pct=round(100*((b1[0]-b0[0])-(b1[1]-b0[1]))/wall/psutil.cpu_count(), 1))), flush=True)
```

**`scripts/rust_rounds.sh`**

```sh
P=venv/Scripts/python
for q in $1; do export QOS=$q; for t in 4 8 0; do
  for n in wavo:v2-q8 telmo:granite-int8 telmo:v3-q8; do $P scripts/rerun.py $n $t 7; done
  for n in fluid:mini rten:v2-int8 wavo:whisper-small.en-q8; do $P scripts/rerun.py $n $t 4; done
done; done
```

**`scripts/ragg.py`**

```python
import json, statistics as st, collections, sys
D = collections.defaultdict(lambda: collections.defaultdict(list)); O = collections.defaultdict(list); ME = {}
for f in sys.argv[1:]:
    for l in open(f):
        r = json.loads(l); k = (r["threads"], r["name"], r["qos"]); O[k].append(r["others_pct"]); ME[k] = r["mem"]
        for c, v in r["s"].items(): D[k][c] += v
g = lambda x: f"{x:.2f}" if x >= 1 else f"{x:.3f}"
def cell(v): v = sorted(v); return " / ".join(map(g, (v[0], st.median(v), v[int(.95*(len(v)-1)+.5)])))
print("| | threads | throttling off: 3.5 s | 11.0 s | 19.1 s | as is: 3.5 s | 11.0 s | 19.1 s |\n|---|---|---|---|---|---|---|---|")
for t in (4, 8, 0):
    for n in dict.fromkeys(k[1] for k in D if k[0] == t):
        print(f"| {n} | {t or 'default'} |", " | ".join(cell(D[t, n, q][c]) if (t, n, q) in D else "" for q in ("high", "asis") for c in ("03", "jfk", "06")), "|")
for k in D: print(k, "procs", len(O[k]), "others", min(O[k]), max(O[k]), ME[k])
```

**`scripts/rgpu.py`**

```python
import sys
from common import *
import subprocess
lib, model, kind = sys.argv[1:4]
cl = clips(["00"] + [f"0{i}" for i in range(1, 9)]); warm = cl.pop("00")
def vram(): return int(subprocess.run(["nvidia-smi","--query-gpu=memory.used","--format=csv,noheader,nounits"],capture_output=True,text=True).stdout)
v0 = vram(); t = time.perf_counter()
o, f = engine(model, kind) if lib == "tcpp" else rust(lib, model, kind)
load = time.perf_counter() - t; w = timed(f, warm)[0]
first = {c: timed(f, a)[0] for c, a in cl.items()}
rep = {c: st.median(timed(f, a)[0] for _ in range(9)) for c, a in cl.items()}
x = sorted(timed(f, cl["04"])[0] for _ in range(20))
fv = list(first.values())
print(f"GPU {os.environ.get('QOS','asis'):4} {lib}:{model}:{kind} load {load:.2f} warm-up {w:.3f} | first pass min/med/max {min(fv):.3f}/{st.median(fv):.3f}/{max(fv):.3f} | repeat", *[f"{len(cl[c])/16000:.1f}s:{rep[c]:.3f}" for c in cl], f"med {st.median(rep.values()):.3f} | 04 x20 {x[0]:.3f}/{st.median(x):.3f}/{x[18]:.3f} | vram+ {vram()-v0} (before {v0}) mem {mem()}", flush=True)
```

**`scripts/rload1.py`**

```python
import sys
from common import *
lib, model, kind = sys.argv[1:4]; a = wav(ROOT/"audio/02.wav")
if lib == "tcpp": import transcribe_cpp
t = time.perf_counter()
o, f = engine(model, kind, 8) if lib == "tcpp" else rust(lib, model, kind, 0)
l = time.perf_counter() - t; r, _ = timed(f, a); print("RES", l, r)
```

**`scripts/rloads.py`**

```python
import sys, subprocess
from common import *
from evict import evict
for spec in sys.argv[1:]:
    lib, model, kind = spec.split(":")
    p = GGUF[model] if lib == "tcpp" else RUST[lib][1][model]
    fs = [q for q in p.rglob("*") if q.is_file()] if p.is_dir() else [p]
    R = {"cold": [], "warm": []}
    for _ in range(3):
        for state in R:
            if state == "cold": [evict(f) for f in fs]
            o = subprocess.run([sys.executable, "scripts/rload1.py", lib, model, kind], capture_output=True, text=True)
            if o.returncode: print("FAILED", spec, o.stderr[-300:]); continue
            R[state].append([float(x) for x in o.stdout.split()[-2:]])
    print("LOAD", spec, *[f"| {s}: load {st.median(x[0] for x in r):.2f} run {st.median(x[1] for x in r):.2f} total {st.median(map(sum, r)):.2f} [{min(map(sum, r)):.2f}-{max(map(sum, r)):.2f}]" for s, r in R.items()], flush=True)
```

**`scripts/rbias.py`**

```python
import sys, pickle, re
from common import *
S = pickle.load(open(ROOT/"audio/wer.pkl", "rb")); w = lambda s: re.findall(r"[a-z']+", s.lower())
for lib, model, kind in (("wavo", "v2-q8", "gpu"), ("telmo", "granite-int8", "cpu")):
    o, f = rust(lib, model, kind); hit = tot = 0; ex = []
    names = sorted({t for _, r in S for t in w(r) if len(t) > 5})
    miss = [(a, r, h, m) for a, r in S for h in [f(a)] for m in [[t for t in w(r) if len(t) > 5 and t not in w(h)]] if m]
    allm = sorted({t for x in miss for t in x[3]})
    for a, r, h, m in miss:
        b = f(a, ",".join(allm)); tot += len(m); got = [t for t in m if t in w(b)]; hit += len(got)
        ex += [(t, h[:0] + " ".join(x for x in w(b) if x not in w(h))) for t in got]
    clean = [a for a, r in S if not any(x[0] is a for x in miss)]
    spoiled = sum(f(a) != f(a, ",".join(allm)) for a in clean)
    print(lib, model, f"list of {len(allm)} words: {hit}/{tot} missed long words recovered; {spoiled}/{len(clean)} other transcripts changed", ex[:6], flush=True)
```

**`scripts/rcoexist.py`**

```python
import sys, threading
from common import *
order, layers = sys.argv[1], int(sys.argv[2]); pcm = wav(ROOT/"audio/jfk.wav"); S = {}
def asr():
    if "a" not in S: S["a"] = rust("wavo", "v2-q8", "gpu")
    return S["a"][1](pcm)
def llm(n=12):
    if "l" not in S:
        from llama_cpp import Llama
        S["l"] = Llama(model_path=str(M/"models/tinyllamas/stories15M-q4_0.gguf"), n_ctx=256, n_gpu_layers=layers, n_threads=4, verbose=False)
    return S["l"]("Once upon a time", max_tokens=n, temperature=0)["choices"][0]["text"]
for x in order: print("STEP", x, {"a": asr, "l": llm}[x](), flush=True)
import llama_cpp; print("llama gpu offload", llama_cpp.llama_supports_gpu_offload(), S["a"][0][0][:120])
wa, wl = asr(), llm(100); ok = {"a": 0, "l": 0}
def many(k, f, w):
    for _ in range(50): ok[k] += f() == w
T = [threading.Thread(target=many, args=("a", asr, wa)), threading.Thread(target=many, args=("l", lambda: llm(100), wl))]
[t.start() for t in T]; [t.join() for t in T]; print("both at once, same text of 50:", ok, flush=True)
```

**`scripts/build_coexist.bat`**

```bat
@echo off
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
set RUSTUP_HOME=%~dp0..\rust\rustup
set CARGO_HOME=%~dp0..\rust\cargo
set "PATH=%CARGO_HOME%\bin;C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja;%PATH%"
set LIBCLANG_PATH=%~dp0..\venv-llama\Lib\site-packages\clang\native
set CMAKE_GENERATOR=Ninja
set CMAKE_CUDA_ARCHITECTURES=89
cd /d %~dp0..\bench-rs\coexist
cargo build --release --features cuda
```
