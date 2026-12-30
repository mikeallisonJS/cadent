# transcribe.cpp on beast: Windows, i9-13900KS, RTX 4090 (measured 2026-12-28, re-run 2026-12-29)

Measurements for the open questions in [`transcribe-cpp-engine.md`](transcribe-cpp-engine.md) §9
("the engine note") and [`native-host-language.md`](native-host-language.md) §9 ("the language
note"), on a Windows desktop in ordinary use. The sections after the
re-run are the first run's, with its tables unchanged and superseded sentences marked. Headlines:

- **Parakeet v2 on a CPU is slower on the engine than on ONNX Runtime at equal threads**, and load
  was not hiding a smaller gap: **2.0 to 2.4 times at 4 threads and 2.1 to 2.6 at 8** in the re-run
  (the first run had 1.8 to 2.3 and 1.3 to 2.1).
- **Windows throttles a background process, and only the engine opts out.** Left alone, Windows
  moves ONNX Runtime and faster-whisper to the E-cores after a few seconds of work, and they run
  2 to 7 times slower. This was not known in the first run and bent several of its numbers.
- **At default threads, as Cadent runs, the engine is still faster** on short and medium clips and
  level at 19 s. Throttled, it is 5 to 13 times faster.
- **On the 4090 the engine wins clearly.** Vulkan does a dictation in about 0.06 s against
  DirectML's 0.46 s (0.94 s throttled), for the same model at the same accuracy.
- **Today's Cadent has lost DirectML for new downloads.** The publisher replaced the ONNX files
  on 2026-12-16; the new ones fail on DirectML, and Cadent's ladder falls to the CPU.
- **The engine cannot share a Windows process with `llama-cpp-python`.** It needs a worker.
- **The accuracy gate passes** for Parakeet v2; the 110M model sits between v2 and today's default.

## Rig

- Intel Core i9-13900KS (8 P-cores and 16 E-cores, 32 threads), 128 GB, Windows 11 Pro
  26100.9711, "Balanced" power plan, NVMe disk (WD SN850X).
- NVIDIA GeForce RTX 4090, 24 GB, driver 621.14.
- CPython 3.12.11. `transcribe-cpp` and `transcribe-cpp-native` 0.6.0; `transcribe-cpp-native-cu12`
  0.6.0 from GitHub Releases, with cuBLAS 12.9.2 and cudart 12.9.79; `onnx-asr` 0.13.0;
  `onnxruntime` 1.32.0 (CPU); `onnxruntime-directml` 1.24.4; `onnxruntime-gpu` 1.32.0 with its
  CUDA 13 wheels; `faster-whisper` 1.2.1 on `ctranslate2` 4.9.5 (Cadent locks 4.8.1);
  `llama-cpp-python` 0.3.38 (Vulkan wheel).
- **Load beside the runs.** The desktop, Docker, Creative Cloud, an audio mixer and the installed
  Cadent were running and were left alone: about 5% of the CPU, with one-second samples up to
  26%. The GPU was at 0% with 3.6 GB of its memory in use. LM Studio was open, no model loaded.
- **Stability.** The box had bugchecked four times early the same morning (00:55 to 01:12).
  It did not crash during these runs.

Clips: the engine's `samples/jfk.wav` (11.0 s) and Cadent's own set from
`scripts/bench_cpu_stt.py --make-set` (SAPI voice). Times are seconds. Memory is from `psutil`
on Windows: `uss` is resident private memory, `rss` the working set, `private` the committed
private bytes that Task Manager calls "commit size".

**Two ONNX exports.** The ONNX repository changed during December, so rows say which files they
used: **current** is `13288b36` (2026-12-23), what a new download gets; **old** is the export
that stood until 2026-12-13, copied from the installed Cadent (encoder SHA-256 `3e0581fd…`).

## Re-run, 2026-12-29

Asked for to separate load from the rest: the same scripts, clips, model revisions and package
versions after a restart. The one version that differs is PyAV, 18.0.0 for the whole run (19.1.0
for the first run's CPU and GPU timings); nothing timed uses it.

### How quiet the machine was

**Not quieter than the first time.** It had been up for 80 minutes.

| | first run | re-run |
|---|---|---|
| Total CPU | about 5% | **13.4%** over a minute before, 13.5% over 30 s after; peaks near 30% |
| CPU used by other processes during a CPU row | not recorded | mostly 9 to 18%, at most 28% |
| GPU | 0%, 3.6 GB in use | 0 to 2%, 3.2 GB in use |

Over 25 s the largest users were Creative Cloud (about one core), Windows' compatibility telemetry
`CompatTelRunner` (0.9), Defender (0.8), the WSL virtual machine (0.8) and a development Electron
app (0.1). Five minutes of waiting did not settle it, and nothing was stopped. So this run cannot
show an idle beast. It can show what load does **not** explain.

### What was really moving the numbers

At 4 threads, ONNX Runtime did the 11 s clip in 0.22 s seven times running, then 0.60 s for every
run after that, in one process. faster-whisper stepped from 0.95 to 1.9 s. The engine never moved.

The cause is Windows' power throttling of background processes (EcoQoS). Each process was run as
Windows treats it, opted out, and forced in, with one `SetProcessInformation` call (`qosdiag.py`;
the core counts are the whole machine's busy cores, so they include the background):

| 11 s clip, 10 runs | as is | opted out | forced in |
|---|---|---|---|
| ONNX Runtime v2, 4 threads | 0.22, then **0.60** | 0.23 throughout | 0.60 throughout |
| busy P-cores / E-cores | 7 / 5, then 2 / 9 | 7 / 5 | 2 / 10 |
| ONNX Runtime v2, default threads | 2.4 to 2.9 | 0.26 to 0.39 | 2.6 to 3.2 |
| faster-whisper `distil-small.en`, 4 threads | 0.95, then **1.9** | 0.94 | 1.9 |
| engine v2 Q8_0, 4 threads | 0.54 | 0.54 to 0.62 | 0.54 to 0.62 |

ggml asks Windows not to throttle its worker threads (`ggml-cpu.c` L2652 at `v0.6.0`: "Newer
Windows 11 versions aggressively park (offline) CPU cores"), and the engine's flat times agree.
ONNX Runtime and CTranslate2 behave as if they do not ask. So every row was run both ways:

- **Throttling off** compares the runtimes' code. Use it for "which is faster".
- **As is** is what an unprepared background process gets, and depends on how long it has run.

The first run was as is, and its ONNX Runtime rows sit between the two, so it was partly throttled.

### CPU rows

Medians for the 3.5 / 11.0 / 19.1 s clips, in seconds. Three processes per cell, 21 runs per clip (13 for
the as-is default-thread rows of the first five models, 12 for Whisper). "Stood" means within 15%
of the first run on every clip, throttling off.

| | threads | first run | re-run, throttling off | re-run, as is | first run stood? |
|---|---|---|---|---|---|
| ONNX Runtime, v2 int8, current | 4 | 0.083 / 0.296 / 0.493 | 0.094 / 0.227 / 0.388 | 0.096 / 0.255 / 1.05 | **no**: re-run is 1.13 / 0.77 / 0.79 of it |
| ONNX Runtime, v2 int8, old | 4 | 0.126 / 0.409 / 0.680 | 0.128 / 0.340 / 0.582 | 0.127 / 0.873 / 1.55 | **no**: re-run is 1.02 / 0.83 / 0.86 of it |
| engine, v2 Q8_0 | 4 | 0.192 / 0.538 / 0.952 | 0.185 / 0.538 / 0.949 | 0.185 / 0.538 / 0.949 | **yes** |
| engine, v2 Q4_K_M | 4 | 0.172 / 0.496 / 0.847 | 0.164 / 0.480 / 0.821 | 0.165 / 0.479 / 0.820 | **yes** |
| engine, 110M Q8_0 | 4 | 0.048 / 0.158 / 0.267 | 0.050 / 0.143 / 0.252 | 0.050 / 0.144 / 0.253 | **yes** |
| faster-whisper, `distil-small.en` | 4 | 1.17 / 1.11 / 1.37 | 0.894 / 0.931 / 1.20 | 1.81 / 1.90 / 2.36 | **no**: re-run is 0.76 / 0.84 / 0.88 of it |
| engine, `whisper-small.en` Q8_0 | 4 | 1.27 / 1.37 / 1.64 | 1.25 / 1.35 / 1.61 | 1.26 / 1.38 / 1.66 | **yes** |
| ONNX Runtime, v2 int8, current | 8 | 0.099 / 0.255 / 0.428 | 0.079 / 0.172 / 0.292 | 0.086 / 0.346 / 0.725 | **no**: re-run is 0.80 / 0.67 / 0.68 of it |
| ONNX Runtime, v2 int8, old | 8 | 0.140 / 0.383 / 0.649 | 0.104 / 0.258 / 0.450 | 0.102 / 0.596 / 0.946 | **no**: re-run is 0.74 / 0.67 / 0.69 of it |
| engine, v2 Q8_0 | 8 | 0.127 / 0.340 / 0.620 | 0.163 / 0.443 / 0.747 | 0.169 / 0.443 / 0.741 | **no**: re-run is 1.28 / 1.30 / 1.20 of it |
| engine, v2 Q4_K_M | 8 | 0.115 / 0.287 / 0.493 | 0.130 / 0.335 / 0.555 | 0.129 / 0.325 / 0.558 | **no**: re-run is 1.13 / 1.17 / 1.13 of it |
| engine, 110M Q8_0 | 8 | 0.039 / 0.103 / 0.177 | 0.047 / 0.124 / 0.217 | 0.046 / 0.127 / 0.213 | **no**: re-run is 1.20 / 1.20 / 1.23 of it |
| faster-whisper, `distil-small.en` | 8 | 1.13 / 1.16 / 1.16 | 0.847 / 0.876 / 1.14 | 1.19 / 1.31 / 1.65 | **no**: re-run is 0.75 / 0.76 / 0.99 of it |
| engine, `whisper-small.en` Q8_0 | 8 | 0.831 / 0.916 / 1.17 | 0.999 / 1.08 / 1.34 | 0.965 / 1.09 / 1.39 | **no**: re-run is 1.20 / 1.18 / 1.15 of it |
| ONNX Runtime, v2 int8, current | default | 0.317 / 0.629 / 0.709 | 0.290 / 0.622 / 0.750 | 2.04 / 2.71 / 3.45 | **yes** |
| ONNX Runtime, v2 int8, old | default | 0.481 / 0.673 / 0.860 | 0.423 / 0.689 / 0.844 | 2.20 / 2.92 / 3.76 | **yes** |
| engine, v2 Q8_0 | default | 0.162 / 0.345 / 0.617 | 0.165 / 0.442 / 0.774 | 0.159 / 0.443 / 0.749 | **no**: re-run is 1.02 / 1.28 / 1.25 of it |
| engine, v2 Q4_K_M | default |  | 0.130 / 0.336 / 0.550 | 0.131 / 0.326 / 0.550 | not run |
| engine, 110M Q8_0 | default |  | 0.046 / 0.123 / 0.204 | 0.052 / 0.124 / 0.206 | not run |
| faster-whisper, `distil-small.en` | default | 1.05 / 1.11 / 1.39 | 0.905 / 0.946 / 1.20 | 1.74 / 1.88 / 2.37 | **no**: re-run is 0.86 / 0.85 / 0.86 of it |
| engine, `whisper-small.en` Q8_0 | default |  | 0.981 / 1.10 / 1.36 | 0.972 / 1.11 / 1.40 | not run |

What explains the rows that did not stand:

- **ONNX Runtime and faster-whisper came out faster**, on a busier machine: throttling, not load.
- **The engine's 8-thread and default rows came out slower**, by 13 to 30%, both ways alike. Its
  4-thread rows did not move. That fits the extra load taking P-cores, though it was not isolated.

**At equal threads, is the engine's Parakeet v2 still slower? Yes, and by more than first
reported.** Engine time over ONNX Runtime's (current files), per clip:

| | first run | re-run, throttling off | re-run, as is |
|---|---|---|---|
| Q8_0, 4 threads | 2.3 / 1.8 / 1.9 | **2.0 / 2.4 / 2.4** | 1.9 / 2.1 / 0.90 |
| Q8_0, 8 threads | 1.3 / 1.3 / 1.4 | **2.1 / 2.6 / 2.6** | 2.0 / 1.3 / 1.0 |
| Q4_K_M, 4 threads | 2.1 / 1.7 / 1.7 | **1.8 / 2.1 / 2.1** | 1.7 / 1.9 / 0.78 |
| Q4_K_M, 8 threads | 1.2 / 1.1 / 1.2 | **1.6 / 1.9 / 1.9** | 1.5 / 0.94 / 0.77 |

The as-is column falls along the clips because they run in that order and throttling arrives
partway. Load may inflate the 8-thread ratios: against the first run's engine times, Q8_0 at 8
threads would be 1.6 to 2.1.

**Does the default-thread result hold? Yes.** Engine Q8_0 over ONNX Runtime is 0.57 / 0.71 / 1.03
with throttling off (first run 0.51 / 0.55 / 0.87), and 0.08 / 0.16 / 0.22 as is. Q4_K_M is ahead
at all three lengths. ONNX Runtime's default pool is slow on this CPU even without throttling, and
erratic: its 11 s clip ranged from 0.26 to 0.70 s in these processes.

**The Whisper pair flips.** With throttling off, `whisper-small.en` on the engine takes 1.3 to 1.5
times as long as `distil-small.en` at 4 threads and 1.2 at 8. The first run had it ahead at 8. As
is, the engine is ahead at both (0.7 and 0.8).

Spread, `min / median / p95`:

| | threads | throttling off: 3.5 s | 11.0 s | 19.1 s | as is: 3.5 s | 11.0 s | 19.1 s |
|---|---|---|---|---|---|---|---|
| ONNX Runtime, v2 int8, current | 4 | 0.085 / 0.094 / 0.124 | 0.215 / 0.227 / 0.263 | 0.376 / 0.388 / 0.401 | 0.086 / 0.096 / 0.140 | 0.210 / 0.255 / 0.628 | 1.04 / 1.05 / 1.08 |
| ONNX Runtime, v2 int8, old | 4 | 0.123 / 0.128 / 0.166 | 0.330 / 0.340 / 0.379 | 0.566 / 0.582 / 0.611 | 0.118 / 0.127 / 0.165 | 0.344 / 0.873 / 0.895 | 1.54 / 1.55 / 1.56 |
| engine, v2 Q8_0 | 4 | 0.180 / 0.185 / 0.190 | 0.528 / 0.538 / 0.554 | 0.939 / 0.949 / 0.960 | 0.178 / 0.185 / 0.212 | 0.528 / 0.538 / 0.573 | 0.926 / 0.949 / 0.970 |
| engine, v2 Q4_K_M | 4 | 0.161 / 0.164 / 0.166 | 0.471 / 0.480 / 0.540 | 0.803 / 0.821 / 0.898 | 0.162 / 0.165 / 0.169 | 0.470 / 0.479 / 0.486 | 0.803 / 0.820 / 0.905 |
| engine, 110M Q8_0 | 4 | 0.048 / 0.050 / 0.052 | 0.137 / 0.143 / 0.148 | 0.247 / 0.252 / 0.258 | 0.048 / 0.050 / 0.055 | 0.137 / 0.144 / 0.165 | 0.244 / 0.253 / 0.285 |
| faster-whisper, `distil-small.en` | 4 | 0.867 / 0.894 / 0.924 | 0.895 / 0.931 / 0.950 | 1.18 / 1.20 / 1.26 | 0.885 / 1.81 / 1.86 | 1.87 / 1.90 / 1.91 | 2.32 / 2.36 / 2.40 |
| engine, `whisper-small.en` Q8_0 | 4 | 1.23 / 1.25 / 1.34 | 1.34 / 1.35 / 1.37 | 1.59 / 1.61 / 1.63 | 1.23 / 1.26 / 1.28 | 1.37 / 1.38 / 1.43 | 1.63 / 1.66 / 1.74 |
| ONNX Runtime, v2 int8, current | 8 | 0.071 / 0.079 / 0.095 | 0.153 / 0.172 / 0.182 | 0.279 / 0.292 / 0.299 | 0.072 / 0.086 / 0.100 | 0.166 / 0.346 / 0.502 | 0.670 / 0.725 / 0.756 |
| ONNX Runtime, v2 int8, old | 8 | 0.096 / 0.104 / 0.126 | 0.243 / 0.258 / 0.279 | 0.429 / 0.450 / 0.487 | 0.095 / 0.102 / 0.128 | 0.256 / 0.596 / 0.678 | 0.927 / 0.946 / 1.02 |
| engine, v2 Q8_0 | 8 | 0.119 / 0.163 / 0.179 | 0.416 / 0.443 / 0.481 | 0.709 / 0.747 / 0.878 | 0.145 / 0.169 / 0.205 | 0.388 / 0.443 / 0.514 | 0.689 / 0.741 / 0.794 |
| engine, v2 Q4_K_M | 8 | 0.122 / 0.130 / 0.138 | 0.313 / 0.335 / 0.375 | 0.529 / 0.555 / 0.576 | 0.118 / 0.129 / 0.137 | 0.315 / 0.325 / 0.334 | 0.538 / 0.558 / 0.584 |
| engine, 110M Q8_0 | 8 | 0.034 / 0.047 / 0.053 | 0.104 / 0.124 / 0.154 | 0.178 / 0.217 / 0.267 | 0.034 / 0.046 / 0.053 | 0.106 / 0.127 / 0.144 | 0.179 / 0.213 / 0.265 |
| faster-whisper, `distil-small.en` | 8 | 0.802 / 0.847 / 0.873 | 0.838 / 0.876 / 0.912 | 1.09 / 1.14 / 1.18 | 0.844 / 1.19 / 1.27 | 1.29 / 1.31 / 1.33 | 1.62 / 1.65 / 1.70 |
| engine, `whisper-small.en` Q8_0 | 8 | 0.947 / 0.999 / 1.08 | 1.05 / 1.08 / 1.10 | 1.30 / 1.34 / 1.54 | 0.949 / 0.965 / 0.977 | 1.06 / 1.09 / 1.30 | 1.36 / 1.39 / 1.41 |
| ONNX Runtime, v2 int8, current | default | 0.141 / 0.290 / 0.579 | 0.264 / 0.622 / 0.701 | 0.673 / 0.750 / 0.854 | 1.58 / 2.04 / 2.57 | 2.58 / 2.71 / 2.80 | 3.22 / 3.45 / 3.77 |
| ONNX Runtime, v2 int8, old | default | 0.181 / 0.423 / 0.756 | 0.283 / 0.689 / 0.746 | 0.744 / 0.844 / 0.926 | 1.97 / 2.20 / 2.24 | 2.76 / 2.92 / 3.55 | 3.67 / 3.76 / 4.42 |
| engine, v2 Q8_0 | default | 0.132 / 0.165 / 0.186 | 0.403 / 0.442 / 0.473 | 0.726 / 0.774 / 0.890 | 0.145 / 0.159 / 0.175 | 0.382 / 0.443 / 0.466 | 0.708 / 0.749 / 0.776 |
| engine, v2 Q4_K_M | default | 0.118 / 0.130 / 0.139 | 0.317 / 0.336 / 0.389 | 0.528 / 0.550 / 0.593 | 0.119 / 0.131 / 0.135 | 0.312 / 0.326 / 0.347 | 0.531 / 0.550 / 0.613 |
| engine, 110M Q8_0 | default | 0.035 / 0.046 / 0.053 | 0.096 / 0.123 / 0.138 | 0.184 / 0.204 / 0.229 | 0.040 / 0.052 / 0.055 | 0.112 / 0.124 / 0.136 | 0.192 / 0.206 / 0.243 |
| faster-whisper, `distil-small.en` | default | 0.866 / 0.905 / 0.930 | 0.892 / 0.946 / 1.00 | 1.17 / 1.20 / 1.22 | 0.876 / 1.74 / 1.86 | 1.86 / 1.88 / 1.92 | 2.32 / 2.37 / 2.39 |
| engine, `whisper-small.en` Q8_0 | default | 0.937 / 0.981 / 1.00 | 1.05 / 1.10 / 1.12 | 1.33 / 1.36 / 1.39 | 0.920 / 0.972 / 1.000 | 1.07 / 1.11 / 1.32 | 1.34 / 1.40 / 1.40 |

### The 4090

Seconds. "Distinct" as in question 5, two processes per cell; "clips" is the fastest and slowest of
the eight, throttling off. Accuracy was not re-run, as no version changed.

| | first run | throttling off | as is | clips | stood? |
|---|---|---|---|---|---|
| engine Vulkan, v2 Q8_0 | 0.055 | 0.060, 0.056 | 0.055, 0.069 | 0.022 to 0.145 | **yes** |
| engine Vulkan, v2 Q4_K_M | 0.054 | 0.059, 0.056 | 0.056, 0.057 | 0.022 to 0.137 | **yes** |
| engine Vulkan, 110M Q8_0 | 0.035 | 0.037, 0.036 | 0.036, 0.037 | 0.015 to 0.083 | **yes** |
| engine CUDA, v2 Q8_0 | 0.083 | 0.087, 0.088 | 0.090, 0.087 | 0.029 to 0.220 | **yes** |
| engine CUDA, v2 Q4_K_M | 0.083 | 0.089, 0.095 | 0.087, 0.085 | 0.031 to 0.233 | **yes** |
| engine CUDA, 110M Q8_0 | 0.052 | 0.057, 0.057 | 0.055, 0.052 | 0.023 to 0.142 | **yes** |
| ONNX Runtime DirectML, v2 int8, old | 0.524 | 0.452, 0.470 | **0.925, 0.950** | 0.386 to 0.632 | **yes**, unthrottled |
| ONNX Runtime CUDA, v2 int8, current | 0.692 | 0.808, 0.963 | **2.88, 2.96** | 0.194 to 1.66 | **no**: slower and erratic |
| ONNX Runtime CUDA, v2 int8, old | 0.767 | 0.960, 1.11 | **3.26, 3.44** | 0.317 to 1.52 | **no**: slower and erratic |
| faster-whisper CUDA, `distil-small.en` | 0.073 | 0.074, 0.073 | 0.136, 0.076 | 0.020 to 0.730 | **yes**, unthrottled |

Vulkan is 8 times faster than DirectML with throttling off and about 15 as is (first run: 9.5).
DirectML and ONNX Runtime's CUDA path slow down when throttled although the model is on the GPU, so
they lean on the CPU. DirectML on the current files was not retried; no version changed.

**The shader cache survived the restart.** The first Vulkan run after it did its first clip in
0.051 s and loaded in 0.82 s, against 4.2 s for the first run ever. The driver's cache file still
carried the previous evening's timestamp just before that run.

### Load plus a first short run

Totals in seconds, median of three, load plus one 2.0 s clip.

| | first run: cold / warm | throttling off: cold / warm | as is: cold / warm | stood? |
|---|---|---|---|---|
| engine CPU, v2 Q8_0 | 0.36 / 0.28 | 0.39 / 0.31 | 0.40 / 0.31 | **yes** |
| engine CPU, v2 Q4_K_M | 0.31 / 0.26 | 0.34 / 0.28 | 0.33 / 0.27 | **yes** |
| engine CPU, 110M Q8_0 | 0.09 / 0.08 | 0.10 / 0.09 | 0.10 / 0.08 | **yes** |
| engine Vulkan, v2 Q8_0 | 0.58 / 0.59 | 0.60 / 0.58 | 0.59 / 0.58 | **yes** |
| engine Vulkan, 110M Q8_0 | 0.17 / 0.17 | 0.18 / 0.17 | 0.19 / 0.18 | **yes** |
| engine CUDA, v2 Q8_0 | 0.61 / 0.61 | 0.62 / 0.60 | 0.62 / 0.61 | **yes** |
| engine CUDA, 110M Q8_0 | 0.28 / 0.28 | 0.29 / 0.27 | 0.29 / 0.27 | **yes** |
| ONNX Runtime CPU, v2 int8, old | 1.25 / 1.40 | 1.55 / 1.53 | 1.51 / 1.54 | **no**: up to 24% slower |
| ONNX Runtime DirectML, v2 int8, old | 4.66 / 4.57 | 4.67 / 4.75 | **6.61 / 7.04** | **yes**, unthrottled |
| ONNX Runtime CUDA, v2 int8, old | 2.18 / 2.04 | 2.41 / 2.47 | 2.36 / 2.50 | **no**: 11 to 21% slower |
| faster-whisper CPU, `distil-small.en` | 1.27 / 1.26 | 1.35 / 1.39 | 1.35 / 1.34 | **yes** |
| faster-whisper CUDA, `distil-small.en` | 0.63 / 0.62 | 0.64 / 0.63 | 0.64 / 0.65 | **yes** |

### Memory

**Every private figure stood**, within 5%, and so did the resident ones, except Parakeet v2 on Vulkan
(up 28 to 43 MiB). MiB, `uss` / `private`; CPU rows at 8 threads. Throttling makes no difference.

| | first run | re-run |
|---|---|---|
| CPU: ONNX Runtime v2 int8, current | 1,168 / 2,026 | 1,168 / 2,026 |
| CPU: ONNX Runtime v2 int8, old | 972 / 1,764 | 970 / 1,762 |
| CPU: engine v2 Q8_0 | 382 / 394 | 382 / 395 |
| CPU: engine v2 Q4_K_M | 381 / 394 | 381 / 394 |
| CPU: engine 110M Q8_0 | 126 / 138 | 127 / 140 |
| CPU: faster-whisper `distil-small.en` | 311 / 2,371 | 311 / 2,371 |
| CPU: engine `whisper-small.en` | 129 / 143 | 130 / 142 |
| Vulkan: v2 Q8_0 | 145 / 1,141 | 188 / 1,194 |
| Vulkan: v2 Q4_K_M | 146 / 898 | 174 / 932 |
| Vulkan: 110M Q8_0 | 101 / 438 | 100 / 438 |
| Engine CUDA: v2 Q8_0 | 543 / 2,023 | 543 / 2,028 |
| Engine CUDA: v2 Q4_K_M | 552 / 1,793 | 553 / 1,796 |
| Engine CUDA: 110M Q8_0 | 528 / 1,441 | 528 / 1,438 |
| DirectML: v2 int8, old | 429 / 2,017 | 436 / 2,037 |
| ONNX Runtime CUDA: v2 int8, current | 1,681 / 3,660 | 1,682 / 3,659 |
| ONNX Runtime CUDA: v2 int8, old | 1,808 / 3,798 | 1,809 / 3,796 |
| faster-whisper CUDA: `distil-small.en` | 635 / 2,525 | 634 / 2,523 |

GPU memory matched question 5's column to within 12 MiB on every row.

**Cadent 0.7.0 as found**, same settings and still on the old ONNX files:

| | first run | re-run |
|---|---|---|
| Up for | 7.7 hours | 2.6 hours |
| Private bytes | 1,974 MiB | 1,988 MiB: **stood** |
| Working set (private part) | 146 MiB (10) | 461 MiB (325): **did not stand**; Windows had trimmed it less |
| CPU, over about two minutes | 0.12% of one core | 0.06% |

### What the re-run leaves open

- **An idle beast.** Both runs had background work, the second more.
- **Whether Windows throttles Cadent itself.** It decides per process, and Cadent has a tray icon,
  a pill and an open microphone that a bench script does not. If it does, one
  `SetProcessInformation` call at start-up would undo it. Cadent's code makes no such call.

## Question 6: Parakeet v2 on a CPU

**Slower at equal threads.** (First run; the re-run above has the better comparison, since these
ONNX Runtime and faster-whisper rows were partly throttled.) One process per row, six runs per clip after
a warm-up, `best / median`. The v2 int8 and v2 Q8_0 rows are the median of three interleaved
processes, as is Q4_K_M at 8 threads; the rest are one process.

| | threads | 3.5 s clip | 11.0 s (`jfk`) | 19.1 s |
|---|---|---|---|---|
| ONNX Runtime, v2 int8, current | 4 | 0.079 / **0.083** | 0.201 / **0.296** | 0.425 / **0.493** |
| engine, v2 Q8_0 | 4 | 0.177 / **0.192** | 0.505 / **0.538** | 0.905 / **0.952** |
| engine, v2 Q4_K_M | 4 | 0.159 / 0.172 | 0.451 / 0.496 | 0.781 / 0.847 |
| engine, 110M Q8_0 | 4 | 0.047 / 0.048 | 0.131 / 0.158 | 0.256 / 0.267 |
| ONNX Runtime, v2 int8, current | 8 | 0.072 / **0.099** | 0.245 / **0.255** | 0.391 / **0.428** |
| engine, v2 Q8_0 | 8 | 0.114 / **0.127** | 0.310 / **0.340** | 0.567 / **0.620** |
| engine, v2 Q4_K_M | 8 | 0.111 / 0.115 | 0.282 / 0.287 | 0.480 / 0.493 |
| engine, 110M Q8_0 | 8 | 0.034 / 0.039 | 0.094 / 0.103 | 0.159 / 0.177 |

The engine note's own `pair.py` design, all four models in one process, eight rotating runs, medians:

| | threads | 3.5 s | 11.0 s | 19.1 s |
|---|---|---|---|---|
| ONNX Runtime, v2 int8, current | 4 | 0.087 | 0.235 | 0.406 |
| engine, v2 Q8_0 | 4 | 0.189 | 0.526 | 0.939 |
| engine, v2 Q4_K_M | 4 | 0.163 | 0.457 | 0.799 |
| engine, 110M Q8_0 | 4 | 0.048 | 0.136 | 0.251 |
| ONNX Runtime, v2 int8, current | 8 | 0.094 | 0.208 | 0.457 |
| engine, v2 Q8_0 | 8 | 0.171 | 0.433 | 0.842 |
| engine, v2 Q4_K_M | 8 | 0.139 | 0.294 | 0.556 |
| engine, 110M Q8_0 | 8 | 0.044 | 0.096 | 0.210 |

So Q8_0 takes 1.8 to 2.3 times as long at 4 threads across both designs. At 8 threads it is 1.3
to 1.4 in separate processes and 1.8 to 2.1 in the shared one. Q4_K_M is 1.7 to 2.1 times at 4
threads and 1.1 to 1.5 at 8.

**The thread count matters more than the runtime.** `cadent/stt.py` passes no session options, so
ONNX Runtime sizes its own pools. On this hybrid CPU that costs it the lead (medians, three
processes each; the old export, two):

| Default threads | 3.5 s | 11.0 s | 19.1 s |
|---|---|---|---|
| ONNX Runtime, v2 int8, current (as Cadent calls it) | 0.317 | 0.629 | 0.709 |
| ONNX Runtime, v2 int8, old (as Cadent calls it) | 0.48 | 0.67 | 0.86 |
| engine, v2 Q8_0, `n_threads=0` | **0.162** | **0.345** | **0.617** |

The re-run confirmed the slow default and added that Windows' throttling makes it several times
worse. For what remains, the likely cause is that `onnx-asr` opens several sessions, each with its
own spinning pool; that was not traced. It would also explain why pinning ONNX Runtime at 8 threads to the eight P-cores
made it slower (0.458, 0.775, 0.927), where the engine got faster (0.126, 0.326, 0.509). Do not
read that pinned pair as a like-for-like result.

**The old export is slower on a CPU**: 0.13, 0.41, 0.68 at 4 threads and 0.14, 0.38, 0.65 at 8.
The first run had the engine at 8 threads level with it. **The re-run does not**: with throttling
off Q8_0 takes 1.6 to 1.7 times as long at 8 threads.

**The Whisper pair** (medians, both in one process, five alternating runs; faster-whisper as
`cadent/stt.py` calls it, int8, beam 5, VAD on):

| | threads | 3.5 s | 11.0 s | 19.1 s |
|---|---|---|---|---|
| faster-whisper, `distil-small.en` | 4 | 1.07 | 1.08 | 1.41 |
| engine, `whisper-small.en` Q8_0 | 4 | 1.26 | 1.43 | 1.59 |
| faster-whisper, `distil-small.en` | 8 | 1.13 | 1.05 | 1.39 |
| engine, `whisper-small.en` Q8_0 | 8 | **0.87** | **0.91** | **1.20** |

**Superseded at 8 threads**: with throttling off, faster-whisper is ahead there too (re-run).

faster-whisper's default thread count matches its 4-thread row (1.06, 1.11, 1.39).

**Memory** after those runs, one process each, CPU, 8 threads (MiB, with about 23 of Python):

| | uss | rss | private |
|---|---|---|---|
| ONNX Runtime, v2 int8, current | 1,168 | 1,191 | 2,026 |
| ONNX Runtime, v2 int8, old | 972 | 997 | 1,764 |
| engine, v2 Q8_0 | **382** | 1,105 | 394 |
| engine, v2 Q4_K_M | 381 | 863 | 394 |
| engine, 110M Q8_0 | 126 | 285 | 138 |
| faster-whisper, `distil-small.en` int8 | 311 | 349 | 2,371 |
| engine, `whisper-small.en` Q8_0 | 129 | 414 | 143 |

**The CUDA wheel's CPU path is about 8 times slower**: v2 Q8_0 at 8 threads took 0.89, 2.85 and
4.93 s. It loads one baseline `ggml-cpu.dll`, where the default wheel picked its `alderlake` tier.

## Question 5: the RTX 4090

Eight clips of distinct lengths (1.4 to 33.7 s) after a warm-up clip. "Distinct" is the median of
the first pass over each; "repeated" is the median over the same clips run five more times. Two
processes per row; the second is shown, the first is in the last column.

| Runtime, model | distinct | slowest clip | repeated | 9.3 s clip | GPU memory | distinct, first process |
|---|---|---|---|---|---|---|
| engine **Vulkan**, v2 Q8_0 | **0.055** | 0.128 | 0.054 | 0.063 | 734 MiB | 0.197 (cold shaders) |
| engine Vulkan, v2 Q4_K_M | 0.054 | 0.125 | 0.054 | 0.060 | 494 | 0.091 (cold shaders) |
| engine Vulkan, 110M Q8_0 | **0.035** | 0.079 | 0.032 | 0.032 | 164 | 0.043 (cold shaders) |
| engine CUDA, v2 Q8_0 | 0.083 | 0.214 | 0.083 | 0.075 | 1,106 | 0.087 |
| engine CUDA, v2 Q4_K_M | 0.083 | 0.233 | 0.083 | 0.075 | 864 | 0.083 |
| engine CUDA, 110M Q8_0 | 0.052 | 0.128 | 0.051 | 0.047 | 536 | 0.054 |
| ONNX Runtime **DirectML**, v2 int8, old | 0.524 | 0.763 | 0.498 | 0.454 | 1,448 | 0.511 |
| ONNX Runtime DirectML, v2 int8, **current** | **fails** | | | | | fails |
| ONNX Runtime CUDA, v2 int8, current | 0.692 | 0.987 | 0.620 | 0.685 | 1,540 | 0.675 |
| ONNX Runtime CUDA, v2 int8, old | 0.767 | 1.569 | 0.849 | 0.750 | 1,534 | 0.763 |
| faster-whisper CUDA, `distil-small.en` float16 | 0.073 | 0.516 | 0.071 | 0.062 | 706 | 0.078 |

GPU memory is the rise in the whole card's use. The 110M model has no ONNX row: `onnx-asr` 0.13
does not list it and the publisher Cadent uses has not exported it.

- **Vulkan beats the engine's own CUDA build**, by 1.5 times, with less memory and no extra wheel.
- **Vulkan pays once for its shaders.** The first Vulkan run on this machine took 4.2 s, and three
  later clips in that process took another 0.6 to 1.5 s each. The next process ran its first clip
  in 0.045 s, so the driver had cached them. A user meets that after installing, and probably
  after a driver update (not tested).
- **No per-length cost afterwards**: distinct and repeated agree, on both backends.

### DirectML fails on the current ONNX files

Every clip raises on the first encode:

```
RUNTIME_EXCEPTION : Non-zero status code returned while running Reshape node. Name:'node_view'
… DmlExecutionProvider\src\MLOperatorAuthorImpl.cpp(2597) … 8007023E
```

- The runtime is not the cause: `onnxruntime.dll` and `DirectML.dll` in the scratch environment
  are byte-identical to the installed Cadent 0.7.0's, and the old files run.
- It began with the 2026-12-16 re-export. The v2 files of 2026-12-16, 2026-12-20 and 2026-12-23
  all fail, and so do the current v3 files.
- Cadent asks for the repository's latest revision (`_fetch_weights` in `cadent/stt.py` names
  none). Driving `make_engine("parakeet", "parakeet-tdt-0.6b-v2", "auto")` from this branch, with
  only the weights path replaced: the old files land on `directml` and take 0.51 s for `jfk`; the
  current files land on **`cpu`** and take 1.50 s.

New Windows downloads of Parakeet therefore run on the CPU with only a log warning. **Correction:** the
first version of this note said existing installs were exposed too. They are not, while their files
are on disk: `cadent/app.py` loads with `local_files_only=True` first. The Cadent on this machine
has started three times since the change, most recently on 2026-12-29, and still has the old files.

## Question 11: load plus a first short run

`Model(...)` and one 2.0 s clip, in a new process, library import excluded. Median of three.
"Cold" evicts the model file from the page cache first (checked: 695 MiB then came from disk,
against 0 warm). Program files and the driver's shader cache stay warm.

| | cold: load + run | warm: load + run |
|---|---|---|
| engine CPU, v2 Q8_0 | 0.25 + 0.11 = **0.36** | 0.16 + 0.12 = 0.28 |
| engine CPU, v2 Q4_K_M | 0.21 + 0.11 = 0.31 | 0.16 + 0.11 = 0.26 |
| engine CPU, 110M Q8_0 | 0.06 + 0.04 = 0.09 | 0.04 + 0.04 = 0.08 |
| engine Vulkan, v2 Q8_0 | 0.54 + 0.04 = **0.58** | 0.55 + 0.04 = 0.59 |
| engine Vulkan, 110M Q8_0 | 0.14 + 0.03 = 0.17 | 0.14 + 0.03 = 0.17 |
| engine CUDA, v2 Q8_0 | 0.48 + 0.13 = 0.61 | 0.48 + 0.13 = 0.61 |
| engine CUDA, 110M Q8_0 | 0.15 + 0.12 = 0.28 | 0.16 + 0.13 = 0.28 |
| ONNX Runtime CPU, v2 int8, old | 0.93 + 0.32 = 1.25 | 0.93 + 0.45 = 1.40 |
| ONNX Runtime DirectML, v2 int8, old | 4.07 + 0.65 = 4.66 | 3.92 + 0.60 = 4.57 |
| ONNX Runtime CUDA, v2 int8, old | 1.54 + 0.63 = 2.18 | 1.51 + 0.62 = 2.04 |
| faster-whisper CPU, `distil-small.en` | 0.47 + 0.80 = 1.27 | 0.46 + 0.80 = 1.26 |
| faster-whisper CUDA, `distil-small.en` | 0.37 + 0.26 = 0.63 | 0.36 + 0.25 = 0.62 |

Totals are medians of the per-process sums, so they can differ from the parts by 0.1. Cadent builds
the DirectML session twice (probe, then keep), so its real load is about double that row. The
first try at the ONNX CUDA row ended with a process that printed no result; its error was not
captured, and the rerun shown here completed all six.

An engine worker can drop its model and reload in under 0.6 s, while the user is still speaking.
This is a fast NVMe disk; a slow one will show more in the cold column.

## Question 4: one Windows process with `llama-cpp-python`

**No.** The engine's 110M model and a small LLM, `coexist.py`. `a` is the engine, `l` the LLM.

| Order | Both on CPU | Both on Vulkan |
|---|---|---|
| `la`, `lal` | **`import transcribe_cpp` fails**: `OSError: [WinError 127] The specified procedure could not be found` | the same |
| `al`, `ala` | runs, with correct output | the engine runs; then **the LLM fails to load** (`Failed to load model from file`) |

Mixed: engine on Vulkan then LLM on CPU runs; engine on CPU then LLM on Vulkan fails to load. The
LLM alone loads and runs with the same GPU setting.

Which copy each library resolved, read from the import tables in the `al` and `ala` processes:

| Importer | `ggml.dll` | `ggml-base.dll` |
|---|---|---|
| `transcribe.dll` | `transcribe_cpp_native\_native\` | `transcribe_cpp_native\_native\` |
| `llama.dll` | **`transcribe_cpp_native\_native\`** | **`transcribe_cpp_native\_native\`** |

`llama.dll` was handed the engine's ggml, and only one copy of each was in the process. (Alone,
it resolves its own.) In the other order `transcribe.dll` fails to load; the likely reason is that
it met llama's older `ggml-base.dll`, but a failed load leaves no table to read. Even the
combinations that run are using another project's build.

## Question 9: accuracy

The 73 utterances (481 s, 1,150 words) and the scoring of `scripts/bench_parakeet.py --wer`.

| | runtime | errors | WER |
|---|---|---|---|
| Parakeet v2 int8, current | ONNX Runtime CPU | 32 | **2.78%** |
| Parakeet v2 int8, old | ONNX Runtime CPU | 34 | 2.96% |
| Parakeet v2 int8, old | ONNX Runtime DirectML | 36 | 3.13% |
| Parakeet v2 Q8_0 | engine: CPU, Vulkan and CUDA | 32 | **2.78%** |
| Parakeet v2 Q4_K_M | engine: CPU / Vulkan | 34 / 35 | 2.96% / 3.04% |
| Parakeet 110M Q8_0 | engine: CPU / Vulkan | 50 / 51 | **4.35%** / 4.43% |
| `whisper-small.en` Q8_0, greedy | engine: CPU and Vulkan | 70 | 6.09% |
| `distil-small.en`, beam 5 (today's default) | faster-whisper: CPU int8 and CUDA float16 | 72 | 6.26% |

`distil-small.en` reproduces the 6.26% in `parakeet-runtime.md` §4b. One error is 0.09 points, so
the v2 rows are not distinguishable from each other; the gaps to 110M and to Whisper are larger.

## Question 7: a GPU that fails at first inference

**It raises, does not fall back, and does not abort.** The device's largest buffer was capped with
ggml's `GGML_VK_FORCE_MAX_BUFFER_SIZE`, so the 110M model loads and a long clip cannot run.

| Forced failure | `backend="vulkan"` | `backend="auto"` |
|---|---|---|
| Device init throws (`TRANSCRIBE_TEST_DEV_INIT_THROW=*`) | `BackendError` at load | **falls back to CPU** |
| Weights do not fit (cap 40 MB) | `OutOfMemory` at load | `OutOfMemory` at load, no fallback |
| Weights fit, inference does not (cap 200 MB, 300 s clip) | `OutOfMemory` from `run()` | `OutOfMemory` from `run()`, no fallback |

After the failed `run()` the same session transcribed `jfk` correctly, still on Vulkan. A probe
has to catch the exception at load and at `run()`, and retry on `backend="cpu"` itself.

Not tested: a lost device or a driver reset, which could still abort the process, and real
exhaustion of the card's memory. Provoking either was not worth it on a box that bugchecks.

## Windows footprint

**Cadent 0.7.0 as found** (language note §9, row 1): installed, up for 7.7 hours, sampled for
two minutes. The configured model is Parakeet v2 on `auto`; `DirectML.dll` was loaded and no
llama.cpp or CTranslate2 library was.

| | |
|---|---|
| Private bytes | **1,974 MiB** |
| Working set | 146 MiB (10 MiB of it private); peak 1,140 MiB |
| CPU | 0.12% of one core |

Windows had trimmed the working set of an idle program, so 146 MiB is not what it needs when
used. Private bytes include memory the graphics driver commits: a bare script with the same model
on DirectML shows 2,015 MiB. The no-model state was not measured, since that needs a settings change.

**The installed tree** (row 2), 436 MiB without the uninstaller and the renamed old executable.
LZMA is one solid pass per group at preset 6, and sums to 110 MiB against a 107 MiB installer.

| Component | Unpacked | Share | LZMA |
|---|---|---|---|
| Qt and PySide6 | 93.1 MiB | 21% | 24.7 MiB |
| ONNX Runtime, DirectML, `onnx_asr` | 69.7 | 16% | 18.5 |
| PyAV (FFmpeg) | 66.5 | 15% | 18.5 |
| CTranslate2 | 59.1 | 14% | 10.5 |
| `llama_cpp` (Vulkan) | 55.0 | 13% | 6.5 |
| Python and its standard library | 26.9 | 6% | 6.7 |
| numpy | 26.4 | 6% | 5.1 |
| `Cadent.exe` (holds the pure-Python modules) | 11.8 | 3% | 11.6 |
| `hf_xet` | 9.0 | 2% | 2.8 |
| `tokenizers` and faster-whisper | 8.4 | 2% | 2.6 |
| Everything else | 10 | 2% | 2 |
| **Speech runtimes** (ONNX, PyAV, CTranslate2, `tokenizers`) | **203.7** | **47%** | **50.1** |

This tree has been upgraded in place since 0.4.0 and may hold a few stale files.

## What this changes

| Claim in the research notes | Here |
|---|---|
| Engine note §4: Parakeet v2 is 1.3 to 1.9 times slower on a CPU | **Confirmed at equal threads, and larger**: 2.0 to 2.6 times with Windows' throttling off. **Contradicted as shipped**: at default threads the engine takes 0.6 to 1.0 of ONNX Runtime's time, and 0.1 to 0.2 when Windows throttles |
| §4: the 110M model is 2.4 times faster than ONNX Runtime's v2 | **Weaker**: 1.5 to 1.9 times at 4 threads and 1.4 to 1.7 at 8 (re-run, throttling off) |
| §4: `whisper-small.en` takes nearly twice as long as `distil-small.en` | **Weaker**: 1.3 to 1.5 times at 4 threads and 1.2 at 8 (re-run, throttling off) |
| §4: a third of the private memory for Parakeet v2 | **Confirmed**: 382 against 1,168 MiB resident private; a fifth by committed bytes |
| §3: whether Vulkan beats Cadent's rungs is unsettled | **Settled for this card**: 8 times faster than DirectML, or 15 when Windows throttles, and faster than CUDA in either runtime |
| §3: the CUDA wheel's CPU fallback is presumably slow | **Confirmed**, about 8 times. With Vulkan ahead, nothing here argues for the CUDA wheel |
| §6: on Windows assume a subprocess until a test passes | **Confirmed**: the test fails. While `llama-cpp-python` stays, the worker is required |
| §6: one probe catches a GPU that fails at inference | **Possible in-process** for allocation failures: they raise. The caller must do the CPU retry |
| §7, §9: accuracy is the first gate | **Passed**: v2 Q8_0 matches ONNX Runtime; 110M beats today's default (4.35% against 6.26%) |
| §7: DirectML's loss is unmeasured | **No loss**, and DirectML is already broken for new downloads |
| Language note §1: speech runtimes are 48% of the macOS app | **Same on Windows**: 47%, 204 MiB unpacked, against about 53 MiB for the engine |
| Language note §8: private memory falls from about 940 MiB to about 400 | **Larger on Windows**: 1,974 MiB committed today; a bare engine process commits 1,141 on Vulkan and 394 on a CPU |
| Language note §9, row 7: is idle-unloading acceptable | **Yes here**: 0.36 s on CPU and 0.58 s on Vulkan from a cold file |

Two things no note asked about:

1. **Cadent's ONNX download should name a revision.** `5ac8d5d6` (2026-12-13) is the last one with
   the files that run on DirectML. This affects 0.7.0 users now, whatever happens with the engine.
2. **Two settings would speed up today's CPU Parakeet on this machine**, if Windows throttles Cadent as
   it did the bench: opting out of throttling (2.71 to 0.62 s for 11 s of audio), then capping ONNX
   Runtime at 8 threads (0.17 s). Check both in Cadent, and on another CPU, before acting.

**Not done:** the no-model Cadent footprint; device loss and real memory exhaustion (question 7);
cold program files and cold shaders beyond the one first run seen (question 11); a second GPU; an
idle machine.

## Commands

Run everything from one scratch directory outside the repository, in Git Bash. The scripts below go
in its `scripts/` folder, and `models/`, `audio/` and `logs/` sit beside it: `common.py` takes the
scratch directory to be its own parent's parent. One timed process at a time; only the CPU accuracy
runs shared the machine, since load does not change WER. `$REPO` is a Cadent checkout and `$CUBLAS`
a folder with the cuBLAS 12 DLLs (Cadent's GPU support pack: `%LOCALAPPDATA%\Cadent\cuda`).

```sh
mkdir -p scripts models audio logs wheels
pip_into() { uv pip install --python "$1/Scripts/python.exe" "${@:2}"; }
COMMON="numpy==2.6.0 huggingface_hub psutil"
for v in venv venv-dml venv-ortcuda venv-cu12 venv-llama; do uv venv --python 3.12.11 $v; done

# venv: the engine (CPU and Vulkan), ONNX Runtime on CPU, faster-whisper
pip_into venv $COMMON transcribe-cpp==0.6.0 onnx-asr==0.13.0 onnxruntime==1.32.0 \
    faster-whisper==1.2.1 ctranslate2==4.9.5 av==18.0.0 pyarrow pywin32 platformdirs
# venv-dml: ONNX Runtime on DirectML
pip_into venv-dml $COMMON onnx-asr==0.13.0 onnxruntime-directml==1.24.4 platformdirs
# venv-ortcuda: ONNX Runtime on CUDA 13
pip_into venv-ortcuda $COMMON onnx-asr==0.13.0 "onnxruntime-gpu[cuda,cudnn]==1.32.0" \
    nvidia-cublas==13.11.0.59 nvidia-cuda-runtime==13.5.76 nvidia-cudnn-cu13==9.29.0.40
# venv-cu12: the engine on CUDA 12
curl -fL --output-dir wheels -O https://github.com/handy-computer/transcribe.cpp/releases/download/v0.6.0/transcribe_cpp_native_cu12-0.6.0-py3-none-win_amd64.whl
pip_into venv-cu12 $COMMON transcribe-cpp==0.6.0 nvidia-cublas-cu12==12.9.2.10 \
    nvidia-cuda-runtime-cu12==12.9.79 wheels/transcribe_cpp_native_cu12-0.6.0-py3-none-win_amd64.whl
# venv-llama: the engine beside llama-cpp-python (question 4)
pip_into venv-llama $COMMON transcribe-cpp==0.6.0 llama-cpp-python==0.3.38 \
    --only-binary llama-cpp-python --index-strategy unsafe-best-match \
    --extra-index-url https://abetlen.github.io/llama-cpp-python/whl/vulkan

PY=venv/Scripts/python.exe
$PY scripts/fetch.py                                                    # models, pinned revisions
$PY "$REPO/scripts/bench_cpu_stt.py" --make-set audio                   # Cadent's own clips
curl -fL -o audio/jfk.wav https://raw.githubusercontent.com/handy-computer/transcribe.cpp/v0.6.0/samples/jfk.wav
```

Which interpreter runs what. `QOS=high` opts a process out of Windows' throttling, `QOS=asis` (the
default) leaves it alone; `ONNX_DIR=parakeet-old` chooses the old ONNX export.

```sh
# question 6, first run
$PY scripts/pair.py 4 8 ort-v2-int8,v2-q8,v2-q4,110m-q8 03,jfk,06       # and 8 threads
$PY scripts/pair.py 4 5 fw-distil-small.en,whisper-small.en-q8 03,jfk,06
$PY scripts/solo.py v2-q8 8 none                                        # threads 0 = the default
# question 6, re-run: every CPU row, one JSON line per process
bash scripts/rounds.sh "asis high" > logs/rounds.jsonl
$PY scripts/qosdiag.py asis ort-v2-int8 4                               # high, eco
# question 5
$PY scripts/gpu.py vulkan v2-q8                                         # v2-q4, 110m-q8
venv-cu12/Scripts/python.exe scripts/gpu.py cuda v2-q8
ONNX_DIR=parakeet-old venv-dml/Scripts/python.exe scripts/gpu.py ort-dml v2-old
venv-ortcuda/Scripts/python.exe scripts/gpu.py ort-cuda v2-current      # and ONNX_DIR=parakeet-old
$PY scripts/gpu.py fw-cuda distil-small.en "$CUBLAS"
# question 11: starts load.py under the right environment for each row
$PY scripts/loads.py "$CUBLAS"
# question 4
venv-llama/Scripts/python.exe scripts/coexist.py la cpu 0               # al, lal, ala; vulkan -1
# question 9
$PY scripts/wer_prep.py "$REPO"
$PY scripts/wer.py "$REPO" cpu v2-q8                                    # other rows: as question 5
# question 7
GGML_VK_FORCE_MAX_BUFFER_SIZE=200000000 $PY scripts/gpufail.py 110m-q8 5 vulkan
# the DirectML ladder check
ONNX_DIR=parakeet-old venv-dml/Scripts/python.exe scripts/ladder.py "$REPO"
```

PyAV 19 breaks faster-whisper 1.2.1's `decode_audio`, which decodes the accuracy set, so `av` is
pinned to 18.0.0. `fetch.py`, `qos.py`, `qosdiag.py`, `rerun.py` and `rounds.sh` were added for the
re-run, and `common.py` gained the `QOS` lines; `solo.py` and `pair.py` were not used in it.

Model revisions: `handy-computer/parakeet-tdt-0.6b-v2-gguf` `58239cf6`,
`parakeet-tdt_ctc-110m-gguf` `1c3f0d53`, `whisper-small.en-gguf` `ab86448a`;
`istupakov/parakeet-tdt-0.6b-v2-onnx` `13288b36` (current), `parakeet-tdt-0.6b-v3-onnx`
`14bad591`; `Systran/faster-distil-whisper-small.en` `ef77d905`; `ggml-org/models` `499bc882`.

**`fetch.py`**

```python
from concurrent.futures import ThreadPoolExecutor
from huggingface_hub import HfApi, snapshot_download
ONNX = ["*.int8.onnx", "nemo128.onnx", "config.json", "vocab.txt"]
JOBS = [("handy-computer/parakeet-tdt-0.6b-v2-gguf", "58239cf6", ["*Q8_0.gguf", "*Q4_K_M.gguf"], None),
        ("handy-computer/parakeet-tdt_ctc-110m-gguf", "1c3f0d53", ["*Q8_0.gguf"], None),
        ("handy-computer/whisper-small.en-gguf", "ab86448a", ["*Q8_0.gguf"], None),
        ("istupakov/parakeet-tdt-0.6b-v2-onnx", "13288b36", ONNX, None),
        ("istupakov/parakeet-tdt-0.6b-v2-onnx", "5ac8d5d6", ONNX, "parakeet-old"),
        ("ggml-org/models", "499bc882", ["tinyllamas/stories15M-q4_0.gguf"], None),
        ("Systran/faster-distil-whisper-small.en", "ef77d905", ["config.json", "preprocessor_config.json", "model.bin", "tokenizer.json", "vocabulary.*"], None)]
def go(job):
    repo, short, patterns, folder = job
    sha = next(c.commit_id for c in HfApi().list_repo_commits(repo) if c.commit_id.startswith(short))
    snapshot_download(repo, revision=sha, allow_patterns=patterns, local_dir="models/" + (folder or repo.split("/")[1]))
    return repo, sha
with ThreadPoolExecutor(6) as ex:
    for r in ex.map(go, JOBS): print(*r, flush=True)
```

**`qos.py`**

```python
import ctypes, os
from ctypes import wintypes as wt
class State(ctypes.Structure): _fields_ = [("Version", wt.ULONG), ("ControlMask", wt.ULONG), ("StateMask", wt.ULONG)]
k = ctypes.WinDLL("kernel32", use_last_error=True); k.GetCurrentProcess.restype = wt.HANDLE
k.SetProcessInformation.argtypes = k.GetProcessInformation.argtypes = [wt.HANDLE, ctypes.c_int, ctypes.c_void_p, wt.DWORD]
def set_qos(mode):
    if mode == "asis": return
    s = State(1, 1, 1 if mode == "eco" else 0)
    if not k.SetProcessInformation(k.GetCurrentProcess(), 4, ctypes.byref(s), ctypes.sizeof(s)): raise ctypes.WinError(ctypes.get_last_error())
def get_qos():
    s = State(1, 0, 0); k.GetProcessInformation(k.GetCurrentProcess(), 4, ctypes.byref(s), ctypes.sizeof(s)); return s.ControlMask, s.StateMask
```

**`common.py`**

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
```

**`pair.py`**

```python
import sys, json
from common import *
threads, reps, names = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3].split(",")
cl = clips(sys.argv[4].split(","))
print("background cpu %", load_now())
mk = {"ort-v2-int8": lambda: ort_v2(threads=threads), "fw-distil-small.en": lambda: fw("cpu", threads)}
eng = {n: (mk[n]() if n in mk else engine(n, "cpu", threads)) for n in names}
warm = next(iter(cl.values()))
for _, f in eng.values(): f(warm)
for c, a in cl.items():
    r = {n: [] for n in names}; tx = {}
    for _ in range(reps):
        for n in names:
            d, tx[n] = timed(eng[n][1], a); r[n].append(d)
    print(f"-- {c} {len(a)/16000:.1f}s threads={threads} reps={reps}")
    for n in names:
        b, m = stats(r[n]); print(f"{n:22} best {b:.3f} median {m:.3f} max {max(r[n]):.3f} | {tx[n][:70]!r}", flush=True)
```

**`solo.py`**

```python
import sys, os
import psutil
name, threads, pin = sys.argv[1], int(sys.argv[2]), sys.argv[3]
if pin == "p": psutil.Process().cpu_affinity(list(range(0, 16, 2)))
from common import *
cl = clips(["03", "jfk", "06"])
base = mem(); bg = load_now()
t = time.perf_counter()
o, f = (ort_v2(threads=threads) if name == "ort-v2-int8" else fw("cpu", threads) if name.startswith("fw") else engine(name, "cpu", threads))
load = time.perf_counter() - t
f(cl["03"])
out = []
for c, a in cl.items():
    ts = [timed(f, a)[0] for _ in range(6)]
    out.append("%s %.3f/%.3f" % (c, *stats(ts)))
print(f"SOLO {name:20} t={threads} pin={pin} load {load:.2f} best/median: {'  '.join(out)} | mem {mem()} base {base} bg {bg}", flush=True)
```

**`rerun.py`**

```python
import sys, json
from common import *
name, threads, reps = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
cl = clips(["03", "jfk", "06"])
def busy():
    c = psutil.cpu_times(); p = psutil.Process().cpu_times()
    return sum(c) - c.idle - getattr(c, "interrupt", 0) - getattr(c, "dpc", 0), p.user + p.system, time.perf_counter()
t = time.perf_counter()
o, f = (ort_v2(threads=threads) if name == "ort-v2-int8" else fw("cpu", threads) if name.startswith("fw") else engine(name, "cpu", threads))
load = time.perf_counter() - t
f(cl["03"]); b0 = busy(); s = {}
for c, a in cl.items(): s[c] = [round(timed(f, a)[0], 4) for _ in range(reps)]
b1 = busy(); wall = b1[2] - b0[2]
print(json.dumps(dict(qos=os.environ.get("QOS", "asis"), name=name + ("-old" if "old" in ONNX.name and "ort" in name else ""), threads=threads, load=round(load, 2), s=s, mem=mem(),
    others_pct=round(100*((b1[0]-b0[0])-(b1[1]-b0[1]))/wall/psutil.cpu_count(), 1))), flush=True)
```

**`rounds.sh`**

```sh
P=venv/Scripts/python
for q in $1; do export QOS=$q; for t in 4 8 0; do
  r=7; [ $q$t = asis0 ] && r=3
  for n in ort-v2-int8 v2-q8 v2-q4 110m-q8; do $P scripts/rerun.py $n $t $r; done
  ONNX_DIR=parakeet-old $P scripts/rerun.py ort-v2-int8 $t $r
  for n in fw-distil-small.en whisper-small.en-q8; do $P scripts/rerun.py $n $t 4; done
done; done
```

**`qosdiag.py`**

```python
import sys, threading
from qos import *
mode = sys.argv[1]; set_qos(mode)
from common import *
name, threads = sys.argv[2], int(sys.argv[3])
o, f = ort_v2(threads=threads) if name.startswith("ort") else fw("cpu", threads) if name.startswith("fw") else engine(name, "cpu", threads)
a = wav(ROOT/"audio/jfk.wav"); f(a); out = []
for i in range(10):
    p0 = psutil.cpu_times(percpu=True); d, _ = timed(f, a); p1 = psutil.cpu_times(percpu=True)
    b = [(y.user+y.system-x.user-x.system)/d for x, y in zip(p0, p1)]
    out.append(f"{d:.2f}(P{sum(b[:16]):.1f}/E{sum(b[16:]):.1f})")
print("QOS", mode, get_qos(), name, threads, *out, flush=True)
```

**`gpu.py`**

```python
import sys, os
kind, name = sys.argv[1], sys.argv[2]
from common import *
import subprocess
NAMES = ["01","02","03","04","05","06","07","08"]
cl = clips(["00"] + NAMES); warm = cl.pop("00"); bg = load_now()
def vram():
    q = subprocess.run(["nvidia-smi","--query-gpu=memory.used,utilization.gpu","--format=csv,noheader,nounits"],capture_output=True,text=True).stdout
    return [int(x) for x in q.split(",")]
v0 = vram()
if kind == "ort-cuda":
    import onnxruntime as ort; ort.preload_dlls()
if kind == "fw-cuda": os.environ["PATH"] = sys.argv[3] + os.pathsep + os.environ["PATH"]
t = time.perf_counter()
if kind == "ort-dml": o, f = ort_v2("DmlExecutionProvider")
elif kind == "ort-cuda": o, f = ort_v2("CUDAExecutionProvider")
elif kind == "fw-cuda": o, f = fw("cuda")
else: o, f = engine(name, kind)
load = time.perf_counter() - t
if kind.startswith("ort"):
    landed = {k: v.get_providers()[0] for k, v in vars(o.asr).items() if hasattr(v, "get_providers")}
elif kind == "fw-cuda": landed = o.model.device
else: landed = (o[0].backend, str(o[0].device))
w = timed(f, warm)[0]
first, second = {}, {}
for c, a in cl.items(): first[c], tx = timed(f, a)
for c, a in cl.items(): second[c] = st.median(timed(f, a)[0] for _ in range(5))
rep = [timed(f, cl["04"])[0] for _ in range(8)]
fv = list(first.values())
print(f"GPU {kind:9} {name:20} load {load:.2f} warmup-run {w:.3f} | distinct first-pass best {min(fv):.3f} median {st.median(fv):.3f} max {max(fv):.3f} | per-clip-first", *[f"{len(cl[c])/16000:.1f}s:{first[c]:.3f}" for c in cl],
  "| per-clip-repeat", *[f"{second[c]:.3f}" for c in cl], f"median {st.median(second.values()):.3f} | 9.3s x8 best/med {stats(rep)} | vram+ {vram()[0]-v0[0]} (before {v0}) mem {mem()} landed {landed} bg {bg}", flush=True)
print("  text:", f(cl["04"])[:150])
```

**`evict.py`**

```python
import sys, ctypes, time
from ctypes import wintypes as wt
k = ctypes.WinDLL("kernel32", use_last_error=True); k.CreateFileW.restype = wt.HANDLE
def evict(p):
    h = k.CreateFileW(str(p), 0x80000000, 1, None, 3, 0x20000000, None)
    assert h != wt.HANDLE(-1).value, ctypes.get_last_error(); k.CloseHandle(wt.HANDLE(h))
if __name__ == "__main__":
    from pathlib import Path
    def rd(p):
        t = time.perf_counter(); n = 0
        with open(p, "rb", buffering=0) as f:
            while b := f.read(1 << 24): n += len(b)
        return n / 1e9 / (time.perf_counter() - t)
    p = sys.argv[1]; rd(p); print("warm GB/s %.1f" % rd(p)); evict(p); print("evicted GB/s %.1f" % rd(p)); print("warm again %.1f" % rd(p))
```

**`load.py`**

```python
import sys, os
from common import *
kind, name = sys.argv[1], sys.argv[2]
a = wav(ROOT/"audio/02.wav")
if kind == "ort-cuda":
    import onnxruntime as ort; ort.preload_dlls()
if kind.startswith("ort"): import onnx_asr
elif kind.startswith("fw"):
    import faster_whisper; os.environ["PATH"] = sys.argv[3] + os.pathsep + os.environ["PATH"]
else: import transcribe_cpp
t = time.perf_counter()
o, f = {"ort-cpu": lambda: ort_v2(threads=8), "ort-dml": lambda: ort_v2("DmlExecutionProvider"), "ort-cuda": lambda: ort_v2("CUDAExecutionProvider"),
        "fw-cpu": lambda: fw("cpu", 8), "fw-cuda": lambda: fw("cuda")}.get(kind, lambda: engine(name, kind, 8))()
l = time.perf_counter() - t; r, _ = timed(f, a)
print("RES", l, r)
```

**`loads.py`**

```python
import subprocess, statistics as st, sys, os
from common import *
from evict import evict
CU = sys.argv[1]; C = [("venv","cpu","v2-q8"),("venv","cpu","v2-q4"),("venv","cpu","110m-q8"),("venv","vulkan","v2-q8"),("venv","vulkan","110m-q8"),
 ("venv-cu12","cuda","v2-q8"),("venv-cu12","cuda","110m-q8"),("venv","ort-cpu","v2-old"),("venv-dml","ort-dml","v2-old"),("venv-ortcuda","ort-cuda","v2-old"),("venv","fw-cpu","distil-small.en"),("venv","fw-cuda","distil-small.en")]
env = dict(os.environ, ONNX_DIR="parakeet-old")
sel = sys.argv[2:]
for v, k, n in [c for c in C if not sel or c[1] in sel]:
    fs = [GGUF[n]] if n in GGUF else list((M/"parakeet-old").glob("*.onnx")) if "ort" in k else [FW/"model.bin"]
    R = {"cold": [], "warm": []}
    for _ in range(3):
        for state in R:
            if state == "cold": [evict(f) for f in fs]
            p = subprocess.run([str(ROOT/v/"Scripts/python.exe"), "scripts/load.py", k, n, CU], capture_output=True, text=True, errors="replace", env=env); o = p.stdout
            if p.returncode: print("FAILED", k, state, hex(p.returncode & 0xffffffff), p.stderr.replace(chr(0), "")[-200:]); continue
            R[state].append(tuple(float(x) for x in next(l for l in o.splitlines() if l.startswith("RES")).split()[1:]))
    print(f"LOAD {k:8} {n:16}", *[f"{s}: load {st.median(x[0] for x in r):.2f} run {st.median(x[1] for x in r):.2f} total med {st.median(sum(x) for x in r):.2f} [{min(sum(x) for x in r):.2f}-{max(sum(x) for x in r):.2f}]" for s, r in R.items()], sep="  ", flush=True)
```

**`coexist.py`**

```python
import sys, ctypes
from common import *
order, asr_b, llm_layers = sys.argv[1], sys.argv[2], int(sys.argv[3])
pcm = wav(ROOT/"audio/jfk.wav")
def asr():
    import transcribe_cpp as t
    with t.Model(str(GGUF["110m-q8"]), backend=asr_b) as m, m.session(n_threads=4) as s: return m.backend, s.run(pcm).text
def llm():
    from llama_cpp import Llama
    l = Llama(model_path=str(M/"models/tinyllamas/stories15M-q4_0.gguf"), n_ctx=256, n_gpu_layers=llm_layers, n_threads=4, verbose=False)
    return l("Once upon a time", max_tokens=12, temperature=0)["choices"][0]["text"]
def loaded(): return sorted({m.path for m in psutil.Process().memory_maps() if "ggml" in m.path.lower() or m.path.lower().endswith(("transcribe.dll", "llama.dll"))})
for step in order:
    print("STEP", step, {"a": asr, "l": llm}[step](), flush=True)
def imports(dll):
    k = ctypes.WinDLL("kernel32"); k.GetModuleHandleW.restype = ctypes.c_void_p; k.GetModuleHandleW.argtypes = [ctypes.c_wchar_p]
    base = k.GetModuleHandleW(dll)
    k.GetModuleHandleExW.argtypes = [ctypes.c_uint32, ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p)]
    k.GetModuleFileNameW.argtypes = [ctypes.c_void_p, ctypes.c_wchar_p, ctypes.c_uint32]
    u32 = lambda a: ctypes.c_uint32.from_address(a).value
    pe = base + u32(base + 0x3c); d = base + u32(pe + 24 + 112 + 8); out = {}
    while u32(d + 12):
        n = ctypes.string_at(base + u32(d + 12)).decode()
        if "ggml" in n.lower():
            fn = ctypes.c_void_p.from_address(base + u32(d + 16)).value; h = ctypes.c_void_p()
            k.GetModuleHandleExW(6, fn, ctypes.byref(h)); b = ctypes.create_unicode_buffer(600); k.GetModuleFileNameW(h, b, 600)
            out[n] = b.value.split("site-packages")[-1]
        d += 20
    return out
for p in loaded(): print("LOADED", p.split("site-packages")[-1])
for p in loaded():
    if p.lower().endswith(("transcribe.dll", "llama.dll", "ggml.dll")) or "ggml-cpu" in p.lower() or "ggml-vulkan" in p.lower(): print("IMPORTS of", p.split("site-packages")[-1], imports(p))
```

**`wer_prep.py`**

```python
import sys, pickle
sys.path.insert(0, sys.argv[1] + "/scripts")
import bench_parakeet as b
pickle.dump(b.load_wer_samples()[:73], open("audio/wer.pkl", "wb"))
```

**`wer.py`**

```python
import sys, os, pickle
sys.path.insert(0, sys.argv[1] + "/scripts")
import bench_parakeet as b
from common import *
kind, name = sys.argv[2], sys.argv[3]
if kind == "fw-cuda": os.environ["PATH"] = sys.argv[4] + os.pathsep + os.environ["PATH"]
o, f = {"ort-cpu": lambda: ort_v2(threads=4), "ort-dml": lambda: ort_v2("DmlExecutionProvider"),
        "fw-cpu": lambda: fw("cpu", 4), "fw-cuda": lambda: fw("cuda")}.get(kind, lambda: engine(name, kind, 4))()
S = pickle.load(open("audio/wer.pkl", "rb")); e = w = 0; hyps = []; el = 0
for a, r in S:
    d, h = timed(f, a); el += d; ref = b.normalize(r); hyps.append(h)
    e += b.edits(ref, b.normalize(h)); w += len(ref)
json.dump(hyps, open(f"logs/hyp-{kind}-{name}-{ONNX.name if 'ort' in kind else ''}.json", "w"))
print(f"WER {kind} {name} {ONNX.name if 'ort' in kind else ''}: n={len(S)} audio {sum(len(a) for a,_ in S)/16000:.0f}s edits {e}/{w} = {100*e/w:.2f}% took {el:.1f}s", flush=True)
```

**`gpufail.py`**

```python
import sys, os
from common import *
key, minutes = sys.argv[1], float(sys.argv[2])
import transcribe_cpp as t
j = wav(ROOT/"audio/jfk.wav"); a = np.tile(j, int(minutes*60/11)+1)[:int(minutes*60*16000)] if minutes else j
try:
    o, f = engine(key, sys.argv[3]); print("MODEL on", o[0].backend, flush=True)
except Exception as e: print("LOAD RAISED", type(e).__name__, str(e)[:200]); sys.exit(3)
for i, x in enumerate((a, j)):
    try: d, tx = timed(f, x); print(f"RUN{i} {len(x)/16000:.0f}s ok {d:.2f}s", tx[:50], "| backend now", o[0].backend, flush=True)
    except Exception as e: print(f"RUN{i} {len(x)/16000:.0f}s RAISED", type(e).__name__, str(e)[:250], flush=True)
```

**`ladder.py`**

```python
import sys, logging
from pathlib import Path
sys.path.insert(0, sys.argv[1])
logging.basicConfig(level=logging.WARNING, format="%(levelname)s %(message)s")
import importlib.metadata as im; im.version = lambda n, v=im.version: "0.7.0" if n == "cadent" else v(n)
import cadent.stt as stt
from common import *
stt._fetch_weights = lambda *a: ONNX
e = stt.make_engine("parakeet", "parakeet-tdt-0.6b-v2", "auto")
print("LADDER", ONNX.name, "landed on", e.device, [round(timed(lambda a: e.transcribe(a,16000), wav(ROOT/"audio"/f"{n}.wav"))[0],3) for n in ("03","jfk","06")])
```
