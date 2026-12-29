# transcribe.cpp on agentx: macOS, M1 Max (measured, 2026-12-28)

HEADLINES

## Rig

- MacBook Pro, Apple M1 Max (8 performance and 2 efficiency cores), 32 GB, macOS 27.3.1 (26C91).
  On mains power, battery at 80%, Low Power Mode off, `caffeinate` held for the whole run. The
  Mac did not sleep and no run was interrupted.
- CPython 3.12.13. `transcribe-cpp` and `transcribe-cpp-native` 0.6.0 (the default macOS arm64
  wheel, whose `backends()` lists `MTL0`, kind `metal`, and `CPU`); `onnx-asr` 0.13.0 on
  `onnxruntime` 1.32.0; `faster-whisper` 1.2.1 on `ctranslate2` 4.9.5, with `av` 18.0.0;
  `llama-cpp-python` 0.3.38, built from source with Metal. Cadent locks `onnxruntime` 1.28.0 on
  macOS and `ctranslate2` 4.8.1, so those two were measured as well and are marked "locked".
- **The ONNX files are the current export**, `istupakov/parakeet-tdt-0.6b-v2-onnx` at `13288b36`
  (2026-12-23), what a new download gets. The export that stood before 2026-12-16 was not measured.
- **Load beside the runs.** The desktop, a coding agent, a remote-desktop client and LM Studio
  (open, no model loaded) were running and were left alone. Every row in question 1 recorded what
  other processes used while it ran: 0.1 to 0.2 of a core and no GPU time to speak of, except
  during four of the 64 rows, when someone was using the screen (up to 1.4 cores and 4 s of GPU
  time in one). Each of those is one round of three, and the medians did not move.
- **Cadent is not installed on this Mac**, and nothing of it was running.

Clips: Cadent's ten from `scripts/bench_cpu_stt.py --make-set`, in this macOS's default voice.
They run from 0.7 to 49.8 s (0.7, 1.4, 2.8, 8.1, 10.2, 15.9, 21.9, 29.7, 35.0, 49.8), where the
August bench's voice gave 1.5 to 30.1 s, so medians do not compare directly with
[`macos-bench-m1max.md`](macos-bench-m1max.md). Times are seconds.

## Question 1: Metal against Cadent's CPU rungs

One process per row, the rows in random order, three rounds, one timed process at a time. After a
2.6 s warm-up clip each process runs the ten clips once; median, p95 (interpolated) and max are
over that first pass, and the table has the median of the three rounds. "Best" takes each clip's
fastest run of six and gives the median of the ten. "Cores" is CPU time over wall time.

| Runtime, model | threads | median | p95 | max | best | cores |
|---|---|---|---|---|---|---|
| engine **Metal**, v2 Q4_K_M | default | **0.129** | 0.390 | 0.453 | 0.129 | 1.7 |
| engine **Metal**, v2 Q8_0 | default | **0.124** | 0.378 | 0.439 | 0.122 | 1.8 |
| engine **Metal**, 110M Q8_0 | default | **0.055** | 0.164 | 0.196 | 0.053 | 1.5 |
| engine Metal, `whisper-small.en` Q8_0 | default | 0.304 | 0.875 | 1.007 | 0.303 | 0.3 |
| **ONNX Runtime, v2 int8, as Cadent calls it** | default | **0.285** | 1.034 | 1.229 | 0.279 | 5.1 |
| the same, locked `onnxruntime` 1.28.0 | default | 0.282 | 1.026 | 1.217 | 0.275 | 5.1 |
| **faster-whisper, `distil-small.en`, as Cadent calls it** | default | **0.865** | 4.863 | 5.970 | 0.844 | 4.5 |
| the same, locked `ctranslate2` 4.8.1 | default | 0.979 | 5.803 | 6.960 | 0.911 | 4.4 |
| engine CPU, v2 Q4_K_M | default | 0.480 | 1.611 | 1.865 | 0.473 | 7.9 |
| engine CPU, v2 Q8_0 | default | 0.350 | 1.206 | 1.401 | 0.346 | 7.9 |
| engine CPU, 110M Q8_0 | default | 0.097 | 0.344 | 0.405 | 0.095 | 7.8 |
| engine CPU, `whisper-small.en` Q8_0 (one round) | default | 0.855 | 2.131 | 2.336 | 0.855 | 7.6 |

The same CPU rows at fixed, equal thread counts:

| Runtime, model | 4 threads: median / p95 | 8 threads: median / p95 |
|---|---|---|
| ONNX Runtime, v2 int8 | **0.320** / 1.171 | **0.211** / 0.729 |
| engine, v2 Q8_0 | 0.628 / 2.057 | 0.351 / 1.215 |
| engine, v2 Q4_K_M | 0.864 / 2.826 | 0.476 / 1.602 |
| engine, 110M Q8_0 | 0.168 / 0.585 | 0.098 / 0.344 |
| faster-whisper, `distil-small.en` | 0.895 / 4.871 (one round) | 0.870 / 6.846 |
| engine, `whisper-small.en` Q8_0 (one round) | 1.423 / 3.445 | 0.831 / 2.097 |

By clip length, first pass, median of three rounds:

| | 0.7 s | 1.4 | 2.8 | 8.1 | 10.2 | 15.9 | 21.9 | 29.7 | 35.0 | 49.8 |
|---|---|---|---|---|---|---|---|---|---|---|
| engine Metal, v2 Q4_K_M | 0.042 | 0.047 | 0.057 | 0.095 | 0.103 | 0.156 | 0.199 | 0.266 | 0.313 | 0.453 |
| engine Metal, 110M Q8_0 | 0.028 | 0.024 | 0.027 | 0.042 | 0.045 | 0.064 | 0.082 | 0.107 | 0.126 | 0.194 |
| ONNX Runtime, v2 int8, default threads | 0.038 | 0.054 | 0.083 | 0.189 | 0.222 | 0.349 | 0.485 | 0.664 | 0.799 | 1.229 |
| ONNX Runtime, v2 int8, 8 threads | 0.034 | 0.058 | 0.081 | 0.156 | 0.167 | 0.255 | 0.343 | 0.464 | 0.567 | 0.858 |
| engine CPU, 110M Q8_0, default threads | 0.010 | 0.016 | 0.025 | 0.064 | 0.075 | 0.118 | 0.172 | 0.231 | 0.271 | 0.405 |
| faster-whisper, `distil-small.en`, default threads | 0.510 | 0.537 | 0.562 | 0.684 | 0.784 | 0.942 | 1.136 | 1.298 | 5.036 | 4.561 |

- **Yes, Metal is faster: 2.2 times for the same model** (v2 Q4_K_M 0.129 s against ONNX Runtime's
  0.285 s), and 6.7 times faster than today's default `distil-small.en` (0.865 s). Against ONNX
  Runtime at its best thread count here, 8, it is 1.6 times.
- **The gain grows with length and is nothing on very short clips**: level at 0.7 s, 1.5 times at
  2.8 s, 2 at 8 s, 2.7 at 50 s. In absolute terms an 8 to 10 s dictation saves 0.1 s against
  today's Parakeet and 0.6 to 0.7 s against today's default.
- **It frees the CPU.** The Metal rows use 1.5 to 1.8 cores for that shorter time, the CPU rows 5
  to 8.
- **On the CPU the engine is slower than ONNX Runtime at equal threads**, as on Windows: Q8_0 2.0
  times at 4 threads and 1.7 at 8, Q4_K_M 2.7 and 2.3. Defaults do not flip it here: the engine
  takes 8 threads by itself, ONNX Runtime about 5, and ONNX Runtime still wins, 0.285 against
  0.350 s.
- **Q8_0, not Q4_K_M, is the faster file on this CPU**, by 1.4 times. On Metal the two are level.
- **ONNX Runtime's default is not its best here either**: 8 threads takes 0.74 of the default's
  time.
- **`distil-small.en` stumbles on the two longest clips**: 3.3 to 9.4 s, changing from run to run,
  against 1.3 s for the 29.7 s one. Runs that differ on the same clip suggest Whisper's
  temperature fallback, which samples; that was not traced. No other row does it.

## Question 9: accuracy on Metal

The 73 utterances (481 s, 1,150 words) and the scoring of `scripts/bench_parakeet.py --wer`.

| | Metal | CPU, here | beast: CPU / Vulkan | Transcripts identical, Metal and CPU |
|---|---|---|---|---|
| Parakeet v2 Q8_0 | 32 errors, **2.78%** | 32, 2.78% | 2.78% / 2.78% | 72 of 73 |
| Parakeet v2 Q4_K_M | 35, **3.04%** | 34, 2.96% | 2.96% / 3.04% | 72 of 73 |
| Parakeet 110M Q8_0 | 50, **4.35%** | 51, 4.43% | 4.35% / 4.43% | 71 of 73 |
| `whisper-small.en` Q8_0 | 70, 6.09% | 70, 6.09% | 6.09% / 6.09% | 70 of 73 |
| ONNX Runtime, v2 int8, current | | 34, 2.96% | 2.78% (CPU) | |
| faster-whisper, `distil-small.en` | | 75, 6.52% | 6.26% (CPU) | |

Every difference between Metal and CPU is one word or a punctuation mark ("Burkett" for
"Burkitt", "Betsi" for "Bitzi"). The engine's scores are beast's to within one error. The two
CPU runtimes Cadent uses today score two and three errors worse on Arm than on beast's x86, which
is inside the noise. **Metal costs no accuracy.**
