# transcribe.cpp against ONNX Runtime on an AMD laptop, Windows (bench, 2026-12-28, re-run 2026-12-29)

Answers questions 5 (AMD half), 6 and 11 of [`transcribe-cpp-engine.md`](transcribe-cpp-engine.md)
§9 and row 2 of [`native-host-language.md`](native-host-language.md) §9, on `minibeast`.

## Rig, and the caveat that goes with it

- HP ZBook Ultra G1a: AMD Ryzen AI Max+ PRO 395 (Zen 5, 16 C / 32 T, two 8-core dies), 128 GB
  unified memory, of which Windows sees 64 GB and the GPU carve-out holds the rest.
- Integrated GPU, reported by the driver as **Radeon 8060S**, driver 32.0.32031.5009.
- Windows 11 Pro build 26300. Mains power, battery full. Power mode Balanced (no overlay) on the
  "HP Optimized (Modern Standby)" plan. Neither was changed.
- CPython 3.12.14, `transcribe-cpp` and `transcribe-cpp-native` 0.6.0, `onnx-asr` 0.13.0, numpy
  2.6.0, `faster-whisper` 1.2.1, `ctranslate2` 4.9.5. ONNX Runtime 1.32.0 for the CPU rows (the
  version q used) and `onnxruntime-directml` 1.24.4 for the DirectML rows (Cadent's Windows build).
- The engine picked `ggml-cpu-cascadelake.dll` for this CPU; the wheel has no Zen 4 or Zen 5 build.
- **The machine was in use, not idle.** A game was open (about 5% of the GPU), with a browser,
  Spotify and a remote-desktop service. Everything outside the bench used 1.5 to 7 of the 32
  logical CPUs, usually about 3. LM Studio was running with no model loaded.

**Which ONNX weights.** `istupakov/parakeet-tdt-0.6b-v2-onnx` was re-exported between 2026-12-16
and 2026-12-23, and the two exports behave differently (§1, §2). "New" is `13288b36` (the current
head, encoder 636 MB); "old" is `5ac8d5d6` (encoder 652 MB), whose three ONNX files are the same,
byte for byte, as the ones the Cadent installed on this machine holds. ONNX Runtime rows are the new
export unless they say old.

Audio is `samples/jfk.wav` (11.0 s) and the ten SAPI clips `scripts/bench_cpu_stt.py --make-set`
writes (1.4 to 56.9 s).

## Re-run with `wavo`, 2026-12-29

Asked for to test whether Windows' background throttling explains §1's swing, and to run `wavo` 0.11.1,
the pure-Rust engine of [`pure-rust-speech-engines.md`](pure-rust-speech-engines.md), on AMD. "The
engine" is still `transcribe.cpp` 0.6.0. **Where this section and §1 to §3 disagree on speed, use this
section**: it has more runs, a known throttling state and 19 s clips as well.

- **CPU: `wavo` is 1.8 to 3.9 times faster than the engine** on the same Q8_0 file (throttling off).
  Against ONNX Runtime it is level or slower at 4 threads and 1.2 to 1.6 times faster at 8 and at the
  defaults.
- **The CPU lead is all VNNI.** With `wavo`'s VNNI path off it is within 18% of the engine at 4 and 8 threads
  from 11 s up, and slower than it at 3.5 s.
- **Radeon, Vulkan: `wavo` is slower**, 0.163 s against 0.090 s at the median length. That is the reverse of
  beast's 4090.
- **Accuracy is the same**: 32 errors in 1,150 words for both, on CPU and Vulkan.
- **Memory: `wavo` holds 696 MiB of private memory on the CPU, the engine 385.** On Vulkan they are close.
- **The swing was throttling up to 3.4 times. The 5.1 was not**: that one is the CPU's second die.

### How quiet the machine was

Not idle, and busier than on the first day. Up 13 days, on mains, same power plan.

| | before | after |
|---|---|---|
| Total CPU | 8.6 to 27%, mostly 9 to 13%, over a minute | 8.5 to 27% over 30 s |
| Game open (same one) | yes: 0.6 cores, 10% of the GPU | yes: 10% of the GPU |
| Remote desktop | encoding video: 0.3 cores, 25% of the video encoder, 5% of the GPU | running |
| GPU memory in use | 4.6 GB dedicated | not read |
| LM Studio | open, no model loaded | same |

During the CPU rows other programs used 6 to 29% of the CPU, 13% at the median. Cadent was not running, so
it could not be measured. Nothing was closed.

### Was the swing throttling?

§1 had the engine at 2.1 to 5.1 times ONNX Runtime's time for one 11 s clip at 4 threads. Each process was
run opted out of throttling, as Windows leaves it, and forced in (`swing.py`). Medians, seconds:

| 11.0 s clip, 4 threads | | throttling off | as is | forced |
|---|---|---|---|---|
| unpinned, alone, 40 runs | ONNX Runtime | 0.179 | 0.181 | **0.333** |
| | engine | 0.664 | 0.636 | 0.677 |
| | `wavo` | 0.208 | 0.207 | **0.364** |
| 4 cores of die 1, two processes | ONNX Runtime | 0.183, 0.202 | 0.178, **0.250** | 0.289, 0.249 |
| | engine | 0.635, 0.684 | 0.629, 0.679 | 0.686, 0.667 |
| | `wavo` | 0.203, 0.208 | 0.200, **0.276** | 0.275, 0.274 |
| 2 cores and their SMT siblings, two processes | ONNX Runtime | 0.299, 0.304 | 0.382, 0.381 | 0.361, 0.367 |
| | engine | 0.996, 0.983 | 1.06, 1.03 | 1.03, 1.01 |
| | `wavo` | 0.323, 0.305 | 0.371, 0.375 | 0.360, 0.366 |
| 4 cores of die 2, two processes | ONNX Runtime | 1.43, 0.289 | 0.256, 0.253 | 0.334, 0.257 |
| | engine | **1.26, 1.28** | **1.27, 1.31** | **1.24, 1.38** |
| | `wavo` | 0.265, 0.254 | 0.392, 0.396 | 0.431, 0.397 |

- **2.1 to 3.4: yes, throttling is enough to explain it.** It slows ONNX Runtime by 1.2 to 1.9 times on
  die 1 and unpinned, and leaves the engine alone. The ratio is 3.7 with it off and 2.0 with it forced.
  In §1 ONNX Runtime was the one that moved, 0.17 to 0.27 s and more. The first run's state
  was not recorded, so this is a match, not proof.
- **5.1: no.** On die 2 the engine takes about 1.3 s whatever the throttling. Windows was leaving that
  die idle (all but 0.1 to 0.7 of the busy CPUs were on die 1 when nothing was pinned). Why the engine
  suffers most there was not established. Nothing that ran unpinned landed there. ONNX Runtime also did badly on it once (1.43 s),
  and that is unexplained too.
- **Throttling is milder here than on beast** (up to 1.9 times against 2 to 7). This CPU has no
  efficiency cores to move work to.
- **`wavo` does not opt out**, so it is slowed 1.3 to 1.8 times. Its as-is rows at 8 threads below were
  mostly throttled, and it still beat the engine by 1.5 to 2 times.

### CPU: did the first run's numbers stand?

Medians for the 3.5 / 11.0 / 33.7 s clips. "Stood" means within 15% on all three clips, throttling off, with
the re-run divided by the first run. Not like for like: §1's Parakeet rows were pinned to die 1 in one process, these
are unpinned, one process per row.

| threads | | first run | re-run, throttling off | re-run, as is | first run stood? |
|---|---|---|---|---|---|
| 4 | ONNX Runtime, v2, new | 0.101 / 0.246 / 0.778 | 0.089 / 0.189 / 0.682 | 0.088 / 0.190 / 0.645 | **no**: 0.88 / 0.77 / 0.88 |
| 4 | engine, v2 Q8_0 | 0.208 / 0.567 / 1.81 | 0.229 / 0.692 / 2.02 | 0.217 / 0.641 / 2.06 | **no**: 1.10 / 1.22 / 1.11 |
| 4 | engine, v2 Q4_K_M | 0.143 / 0.385 / 1.32 | 0.143 / 0.419 / 1.39 | 0.151 / 0.447 / 1.41 | **yes**: 1.00 / 1.09 / 1.05 |
| 4 | engine, 110M Q8_0 | 0.056 / 0.158 / 0.569 | 0.064 / 0.183 / 0.634 | 0.060 / 0.176 / 0.643 | **no**: 1.15 / 1.16 / 1.11 |
| 4 | ONNX Runtime, v2, old | 0.144 / 0.287 / 0.819 | 0.107 / 0.249 / 0.847 | 0.108 / 0.253 / 0.866 | **no**: 0.74 / 0.87 / 1.03 |
| 4 | faster-whisper, `distil-small.en` | 0.990 / 1.01 / 4.41 | 1.02 / 1.01 / 5.78 | 1.01 / 1.07 / 5.05 | **no**: 1.04 / 1.00 / 1.31 |
| 4 | engine, `whisper-small.en` | 1.26 / 1.47 / 3.70 | 1.31 / 1.48 / 3.52 | 1.35 / 1.42 / 3.55 | **yes**: 1.04 / 1.01 / 0.95 |
| 8 | ONNX Runtime, v2, new | 0.085 / 0.178 / 0.603 | 0.101 / 0.202 / 0.616 | 0.112 / 0.218 / 0.669 | **no**: 1.19 / 1.13 / 1.02 |
| 8 | engine, v2 Q8_0 | 0.141 / 0.372 / 1.22 | 0.175 / 0.485 / 1.53 | 0.172 / 0.483 / 1.54 | **no**: 1.24 / 1.30 / 1.25 |
| 8 | engine, v2 Q4_K_M | 0.104 / 0.268 / 0.869 | 0.138 / 0.328 / 1.04 | 0.124 / 0.309 / 0.994 | **no**: 1.33 / 1.22 / 1.20 |
| 8 | engine, 110M Q8_0 | 0.044 / 0.115 / 0.373 | 0.056 / 0.141 / 0.463 | 0.052 / 0.136 / 0.469 | **no**: 1.26 / 1.23 / 1.24 |
| 8 | ONNX Runtime, v2, old | 0.128 / 0.240 / 0.638 | 0.115 / 0.245 / 0.835 | 0.133 / 0.309 / 0.904 | **no**: 0.89 / 1.02 / 1.31 |
| 8 | faster-whisper, `distil-small.en` | 1.25 / 1.27 / 5.87 | 0.972 / 1.02 / 4.96 | 1.35 / 1.41 / 7.34 | **no**: 0.78 / 0.81 / 0.84 |
| 8 | engine, `whisper-small.en` | 1.07 / 1.19 / 2.98 | 1.10 / 1.36 / 3.03 | 1.03 / 1.20 / 2.98 | **yes**: 1.03 / 1.14 / 1.02 |

Default thread counts were not run the first time. Against the first run, ONNX Runtime's new export came
out faster at 4 threads. The engine's Parakeet rows came out 20 to 33% slower at 8 threads, throttled or not, so
that is not throttling; more background load and no pinning are the likely causes, not separated.

**So the engine's gap to ONNX Runtime is wider than §1 says**: 2.6 to 3.7 times at 4 threads, 1.7 to 2.6
at 8 and 1.2 to 2.6 at the defaults for Q8_0, new export, throttling off.

### CPU: `wavo` beside the others

Seconds, as min / **median** / p95. Three rounds, one process per row per round, the rows taking turns within
each round: 15 runs per clip (6 for Whisper). `wavo`'s thread count uses the one-line patch from the
pure-Rust note; its default is all 32.

**Throttling off**

| threads | | 3.5 s | 11.0 s | 19.1 s | 33.7 s |
|---|---|---|---|---|---|
| 4 | `wavo`, v2 Q8_0 | 0.102 / **0.112** / 0.119 | 0.201 / **0.216** / 0.262 | 0.321 / **0.334** / 0.395 | 0.614 / **0.636** / 0.659 |
| 4 | engine, v2 Q8_0 | 0.199 / **0.229** / 0.281 | 0.620 / **0.692** / 0.777 | 1.11 / **1.15** / 1.39 | 1.93 / **2.02** / 2.21 |
| 4 | engine, v2 Q4_K_M | 0.138 / **0.143** / 0.154 | 0.389 / **0.419** / 0.465 | 0.730 / **0.767** / 0.919 | 1.32 / **1.39** / 1.51 |
| 4 | engine, 110M Q8_0 | 0.055 / **0.064** / 0.080 | 0.163 / **0.183** / 0.222 | 0.305 / **0.338** / 0.405 | 0.585 / **0.634** / 0.733 |
| 4 | ONNX Runtime, v2, new | 0.082 / **0.089** / 0.105 | 0.173 / **0.189** / 0.238 | 0.296 / **0.331** / 0.364 | 0.599 / **0.682** / 0.852 |
| 4 | ONNX Runtime, v2, old | 0.095 / **0.107** / 0.114 | 0.233 / **0.249** / 0.291 | 0.400 / **0.430** / 0.470 | 0.815 / **0.847** / 0.955 |
| 4 | `wavo`, v2 Q8_0, VNNI off | 0.292 / **0.309** / 0.337 | 0.605 / **0.656** / 0.711 | 0.951 / **0.973** / 1.00 | 1.63 / **1.69** / 1.94 |
| 4 | `wavo`, `whisper-small.en` | 1.06 / **1.11** / 1.17 | 1.14 / **1.23** / 1.27 | 1.46 / **1.48** / 1.78 | 2.85 / **2.88** / 3.46 |
| 4 | engine, `whisper-small.en` | 1.25 / **1.31** / 1.60 | 1.41 / **1.48** / 1.77 | 1.77 / **1.82** / 1.86 | 3.50 / **3.52** / 4.01 |
| 4 | faster-whisper, `distil-small.en` | 1.00 / **1.02** / 1.04 | 1.00 / **1.01** / 1.06 | 1.27 / **1.29** / 1.48 | 5.04 / **5.78** / 6.60 |
| 8 | `wavo`, v2 Q8_0 | 0.069 / **0.074** / 0.080 | 0.140 / **0.148** / 0.156 | 0.260 / **0.271** / 0.285 | 0.450 / **0.480** / 0.506 |
| 8 | engine, v2 Q8_0 | 0.167 / **0.175** / 0.194 | 0.468 / **0.485** / 0.509 | 0.835 / **0.849** / 0.892 | 1.48 / **1.53** / 1.76 |
| 8 | engine, v2 Q4_K_M | 0.121 / **0.138** / 0.173 | 0.304 / **0.328** / 0.397 | 0.534 / **0.548** / 0.651 | 0.965 / **1.04** / 1.13 |
| 8 | engine, 110M Q8_0 | 0.046 / **0.056** / 0.065 | 0.130 / **0.141** / 0.165 | 0.235 / **0.249** / 0.296 | 0.437 / **0.463** / 0.501 |
| 8 | ONNX Runtime, v2, new | 0.088 / **0.101** / 0.121 | 0.168 / **0.202** / 0.230 | 0.306 / **0.327** / 0.387 | 0.596 / **0.616** / 0.739 |
| 8 | ONNX Runtime, v2, old | 0.102 / **0.115** / 0.155 | 0.221 / **0.245** / 0.317 | 0.387 / **0.437** / 0.533 | 0.760 / **0.835** / 0.982 |
| 8 | `wavo`, v2 Q8_0, VNNI off | 0.197 / **0.211** / 0.235 | 0.442 / **0.458** / 0.496 | 0.681 / **0.718** / 0.765 | 1.20 / **1.27** / 1.38 |
| 8 | `wavo`, `whisper-small.en` | 0.833 / **0.869** / 0.904 | 0.959 / **0.998** / 1.07 | 1.30 / **1.34** / 1.41 | 2.53 / **2.74** / 2.98 |
| 8 | engine, `whisper-small.en` | 0.989 / **1.10** / 1.24 | 1.13 / **1.36** / 1.67 | 1.44 / **1.60** / 1.78 | 2.86 / **3.03** / 3.17 |
| 8 | faster-whisper, `distil-small.en` | 0.925 / **0.972** / 1.01 | 0.960 / **1.02** / 1.10 | 1.29 / **1.42** / 1.59 | 3.74 / **4.96** / 6.91 |
| default | `wavo`, v2 Q8_0 | 0.081 / **0.091** / 0.111 | 0.152 / **0.157** / 0.171 | 0.242 / **0.262** / 0.278 | 0.364 / **0.422** / 0.450 |
| default | engine, v2 Q8_0 | 0.160 / **0.166** / 0.172 | 0.463 / **0.487** / 0.509 | 0.829 / **0.925** / 0.983 | 1.50 / **1.63** / 1.73 |
| default | engine, v2 Q4_K_M | 0.115 / **0.124** / 0.129 | 0.298 / **0.316** / 0.327 | 0.514 / **0.551** / 0.615 | 0.910 / **0.972** / 1.06 |
| default | engine, 110M Q8_0 | 0.048 / **0.053** / 0.059 | 0.132 / **0.142** / 0.157 | 0.235 / **0.242** / 0.258 | 0.421 / **0.449** / 0.545 |
| default | ONNX Runtime, v2, new | 0.117 / **0.143** / 0.179 | 0.199 / **0.230** / 0.293 | 0.344 / **0.378** / 0.406 | 0.578 / **0.629** / 0.768 |
| default | ONNX Runtime, v2, old | 0.128 / **0.157** / 0.193 | 0.253 / **0.290** / 0.370 | 0.448 / **0.502** / 0.540 | 0.757 / **0.834** / 0.929 |
| default | `wavo`, v2 Q8_0, VNNI off | 0.168 / **0.199** / 0.234 | 0.342 / **0.367** / 0.391 | 0.523 / **0.587** / 0.627 | 0.896 / **0.994** / 1.05 |
| default | `wavo`, `whisper-small.en` | 0.717 / **0.776** / 0.829 | 0.841 / **0.884** / 0.958 | 1.13 / **1.15** / 1.26 | 2.18 / **2.22** / 2.29 |
| default | engine, `whisper-small.en` | 0.974 / **1.01** / 1.04 | 1.13 / **1.15** / 1.25 | 1.45 / **1.48** / 1.50 | 2.85 / **2.92** / 3.40 |
| default | faster-whisper, `distil-small.en` | 1.01 / **1.05** / 1.11 | 1.05 / **1.09** / 1.17 | 1.27 / **1.34** / 1.40 | 3.78 / **4.87** / 6.00 |

**As Windows leaves it**

| threads | | 3.5 s | 11.0 s | 19.1 s | 33.7 s |
|---|---|---|---|---|---|
| 4 | `wavo`, v2 Q8_0 | 0.105 / **0.107** / 0.148 | 0.196 / **0.208** / 0.252 | 0.337 / **0.348** / 0.437 | 0.631 / **0.655** / 0.966 |
| 4 | engine, v2 Q8_0 | 0.204 / **0.217** / 0.235 | 0.576 / **0.641** / 0.683 | 1.10 / **1.20** / 1.37 | 1.96 / **2.06** / 2.13 |
| 4 | engine, v2 Q4_K_M | 0.138 / **0.151** / 0.161 | 0.409 / **0.447** / 0.489 | 0.726 / **0.772** / 0.921 | 1.33 / **1.41** / 1.64 |
| 4 | engine, 110M Q8_0 | 0.051 / **0.060** / 0.066 | 0.159 / **0.176** / 0.188 | 0.308 / **0.330** / 0.345 | 0.580 / **0.643** / 0.756 |
| 4 | ONNX Runtime, v2, new | 0.080 / **0.088** / 0.094 | 0.169 / **0.190** / 0.216 | 0.306 / **0.323** / 0.354 | 0.594 / **0.645** / 0.690 |
| 4 | ONNX Runtime, v2, old | 0.102 / **0.108** / 0.122 | 0.232 / **0.253** / 0.269 | 0.412 / **0.429** / 0.466 | 0.798 / **0.866** / 0.986 |
| 4 | `wavo`, v2 Q8_0, VNNI off | 0.296 / **0.348** / 0.379 | 0.600 / **0.652** / 0.703 | 0.947 / **1.02** / 1.11 | 1.61 / **1.73** / 2.23 |
| 4 | `wavo`, `whisper-small.en` | 1.03 / **1.50** / 2.04 | 1.15 / **1.71** / 2.29 | 1.52 / **2.10** / 2.66 | 2.91 / **4.20** / 5.28 |
| 4 | engine, `whisper-small.en` | 1.32 / **1.35** / 1.50 | 1.41 / **1.42** / 1.44 | 1.80 / **1.83** / 1.90 | 3.48 / **3.55** / 3.84 |
| 4 | faster-whisper, `distil-small.en` | 0.987 / **1.01** / 1.01 | 1.03 / **1.07** / 1.17 | 1.30 / **1.48** / 1.56 | 4.05 / **5.05** / 7.65 |
| 8 | `wavo`, v2 Q8_0 | 0.085 / **0.117** / 0.125 | 0.170 / **0.240** / 0.251 | 0.313 / **0.432** / 0.463 | 0.543 / **0.769** / 0.818 |
| 8 | engine, v2 Q8_0 | 0.164 / **0.172** / 0.176 | 0.470 / **0.483** / 0.500 | 0.832 / **0.883** / 0.944 | 1.45 / **1.54** / 1.73 |
| 8 | engine, v2 Q4_K_M | 0.116 / **0.124** / 0.141 | 0.299 / **0.309** / 0.321 | 0.536 / **0.544** / 0.628 | 0.957 / **0.994** / 1.09 |
| 8 | engine, 110M Q8_0 | 0.048 / **0.052** / 0.080 | 0.128 / **0.136** / 0.144 | 0.233 / **0.249** / 0.289 | 0.437 / **0.469** / 0.574 |
| 8 | ONNX Runtime, v2, new | 0.092 / **0.112** / 0.135 | 0.189 / **0.218** / 0.288 | 0.319 / **0.353** / 0.455 | 0.614 / **0.669** / 0.865 |
| 8 | ONNX Runtime, v2, old | 0.114 / **0.133** / 0.162 | 0.243 / **0.309** / 0.389 | 0.434 / **0.516** / 0.613 | 0.795 / **0.904** / 1.17 |
| 8 | `wavo`, v2 Q8_0, VNNI off | 0.212 / **0.243** / 0.338 | 0.450 / **0.529** / 0.728 | 0.710 / **0.836** / 1.18 | 1.19 / **1.29** / 1.93 |
| 8 | `wavo`, `whisper-small.en` | 1.40 / **1.45** / 1.46 | 1.57 / **1.59** / 1.64 | 1.93 / **1.98** / 2.11 | 3.65 / **3.80** / 3.94 |
| 8 | engine, `whisper-small.en` | 0.988 / **1.03** / 1.07 | 1.12 / **1.20** / 1.24 | 1.47 / **1.55** / 1.63 | 2.86 / **2.98** / 3.44 |
| 8 | faster-whisper, `distil-small.en` | 1.29 / **1.35** / 1.40 | 1.32 / **1.41** / 1.44 | 1.79 / **1.81** / 1.82 | 6.30 / **7.34** / 7.45 |
| default | `wavo`, v2 Q8_0 | 0.077 / **0.096** / 0.146 | 0.142 / **0.152** / 0.234 | 0.256 / **0.268** / 0.389 | 0.405 / **0.439** / 0.607 |
| default | engine, v2 Q8_0 | 0.155 / **0.177** / 0.223 | 0.470 / **0.487** / 0.613 | 0.812 / **0.828** / 0.968 | 1.49 / **1.68** / 1.83 |
| default | engine, v2 Q4_K_M | 0.115 / **0.131** / 0.162 | 0.294 / **0.308** / 0.368 | 0.512 / **0.567** / 0.619 | 0.916 / **0.966** / 1.09 |
| default | engine, 110M Q8_0 | 0.046 / **0.049** / 0.055 | 0.127 / **0.134** / 0.145 | 0.227 / **0.238** / 0.252 | 0.426 / **0.440** / 0.470 |
| default | ONNX Runtime, v2, new | 0.128 / **0.142** / 0.167 | 0.213 / **0.257** / 0.299 | 0.340 / **0.407** / 0.456 | 0.602 / **0.669** / 0.851 |
| default | ONNX Runtime, v2, old | 0.137 / **0.172** / 0.197 | 0.242 / **0.326** / 0.365 | 0.436 / **0.511** / 0.568 | 0.752 / **0.948** / 1.03 |
| default | `wavo`, v2 Q8_0, VNNI off | 0.175 / **0.240** / 0.277 | 0.338 / **0.453** / 0.490 | 0.529 / **0.694** / 0.727 | 0.925 / **1.23** / 1.28 |
| default | `wavo`, `whisper-small.en` | 0.709 / **0.872** / 1.05 | 0.834 / **1.00** / 1.18 | 1.10 / **1.30** / 1.55 | 2.23 / **2.57** / 2.88 |
| default | engine, `whisper-small.en` | 0.982 / **1.01** / 1.04 | 1.11 / **1.15** / 1.17 | 1.47 / **1.50** / 1.54 | 2.82 / **2.92** / 3.33 |
| default | faster-whisper, `distil-small.en` | 0.971 / **1.35** / 1.73 | 0.988 / **1.37** / 1.79 | 1.27 / **1.86** / 2.28 | 3.71 / **6.55** / 8.18 |

`wavo` v2 Q8_0 against each, throttling off: how many times longer the other takes, 3.5 / 11.0 / 19.1 / 33.7 s.

| | 4 threads | 8 threads | default |
|---|---|---|---|
| engine, v2 Q8_0 | 2.0 / 3.2 / 3.4 / 3.2 | 2.4 / 3.3 / 3.1 / 3.2 | 1.8 / 3.1 / 3.5 / 3.9 |
| engine, v2 Q4_K_M | 1.3 / 1.9 / 2.3 / 2.2 | 1.9 / 2.2 / 2.0 / 2.2 | 1.4 / 2.0 / 2.1 / 2.3 |
| engine, 110M Q8_0 | **0.6 / 0.9** / 1.0 / 1.0 | **0.8** / 1.0 / 0.9 / 1.0 | **0.6** / 0.9 / 0.9 / 1.1 |
| ONNX Runtime, v2, new export | **0.8 / 0.9** / 1.0 / 1.1 | 1.4 / 1.4 / 1.2 / 1.3 | 1.6 / 1.5 / 1.4 / 1.5 |

- **Unlike on beast, `wavo` is not the fastest at Parakeet v2 in every cell.** At 4 threads ONNX Runtime is ahead on
  short clips.
- **The engine's 110M model is as fast as `wavo`'s v2 or faster**, at more errors (below).
- **Whisper**: `wavo` is ahead of the engine by 1.1 to 1.4 times with throttling off. As is, at 4 and 8
  threads, it falls behind.

### Which CPU path `wavo` takes

It reports `AVX2+FMA, AVX-VNNI`. The chip also has AVX-512 VNNI, but `wavo` prefers AVX-VNNI when both exist
and has no 512-bit path in either case (`src/cpu/mod.rs`, `vnni()`).
`WAVO_KERNELS=portable` turns VNNI off and leaves AVX2 on. That is the "VNNI off" row:

- `wavo` gets 2.2 to 3.1 times slower.
- At 4 and 8 threads its 11 to 34 s medians are then within 18% of the engine's, slightly ahead. At
  3.5 s the engine wins.
- At the defaults it stays 1.3 to 1.6 times ahead from 11 s up, on 32 threads.
- It is then well behind ONNX Runtime. This agrees with q's replication.

### The Radeon

Ten clips of distinct lengths after one warm-up clip, five processes per row, three with throttling off and two as is; the setting made no
clear difference. Two processes for Whisper. Medians, seconds:

| first pass over each length | median of ten | 3.5 s | 9.3 s | 11.8 s | 19.1 s | 33.7 s | 56.9 s | 9.3 s clip, 15 more runs |
|---|---|---|---|---|---|---|---|---|
| `wavo`, v2 Q8_0 | **0.163** | 0.071 | 0.105 | 0.138 | 0.189 | 0.329 | 0.547 | 0.106 |
| engine, v2 Q8_0 | **0.090** | 0.039 | 0.079 | 0.080 | 0.101 | 0.167 | 0.305 | 0.088 |
| engine, v2 Q4_K_M | 0.093 | 0.039 | 0.079 | 0.080 | 0.106 | 0.207 | 0.336 | 0.081 |
| engine, 110M Q8_0 | 0.051 | 0.024 | 0.043 | 0.043 | 0.058 | 0.095 | 0.159 | 0.045 |
| `wavo`, `whisper-small.en` Q8_0 | 0.286 | 0.208 | 0.237 | 0.265 | 0.307 | 0.598 | 0.960 | 0.235 |
| engine, `whisper-small.en` Q8_0 | 0.228 | 0.126 | 0.165 | 0.201 | 0.254 | 0.471 | 0.782 | 0.158 |

- **`wavo` is 1.3 to 2.0 times slower than the engine on every length.** Up to about 12 s of speech, Vulkan
  gains it little over its own CPU path at 8 threads (0.148 s for the 11.0 s clip there).
- **Part of the cause is cooperative matrices.** The engine uses the AMD driver's `KHR_coopmat`.
  `wavo` supports it only on NVIDIA and on Linux's RADV driver, and reports `kernels: Portable` here. Turning it
  off in the engine (`GGML_VK_DISABLE_COOPMAT=1`), same session: `wavo` 0.173 to 0.175, engine without it
  0.138, engine with it 0.115. So it explains under half of the gap. The first process without it
  also had to build its shaders (0.195 s) and is left out, so that figure is one process.
- **Neither pays for a new length.** First sight and repeats agree for both.
- **First run ever:** `wavo` took 2.22 s to load, then 0.29 s in the second process. The second
  process did not pay. **A different program did**: the Rust binary below took 3.1 s the first time and
  0.33 s the second, though Python had already built the same shaders. The engine's own first
  run was measured in §2 (2.68 s).
- **DX12 fails, as on beast**, at load: "Device::create_compute_pipeline, label = 'conv_glu' … error X3663: thread
  sync operation found in varying flow". Tried twice. So it is not specific to the 4090. `wavo` picks
  Vulkan by itself.

### Accuracy

The 73 utterances and scoring of the beast note, 1,150 words.

| | CPU errors | Vulkan errors | WER |
|---|---|---|---|
| **`wavo`, v2 Q8_0** | 32 | 32 | **2.78%** |
| engine, v2 Q8_0 | 32 | 32 | 2.78% |
| engine, v2 Q4_K_M | 34 | 35 | 2.96%, 3.04% |
| ONNX Runtime, v2 int8, new export | 34 | – | 2.96% |
| engine, 110M Q8_0 | 52 | 52 | 4.52% |
| `wavo`, `whisper-small.en` Q8_0 | 70 | 70 | 6.09% |
| engine, `whisper-small.en` Q8_0 | 70 | 69 | 6.09%, 6.00% |

`wavo` and the engine gave the same transcript, letter for letter, on 66 of 73 utterances on the CPU and 72 of
73 on Vulkan, as on beast. ONNX Runtime and the 110M model scored two errors more here than on beast (32 and
50 there); why was not looked into.

### Load and first run

A fresh process, then a 2.0 s clip. Median of three (range), seconds, load plus first run. "Cold" evicts the
model file from Windows' cache; shaders were already built. `wavo` on its default threads, the engine on 8.

| | cold | warm |
|---|---|---|
| `wavo`, v2 Q8_0, CPU | 0.42 (0.40-0.49) | **0.24** (0.23-0.24) |
| engine, v2 Q8_0, CPU | 0.45 (0.44-0.46) | 0.36 (0.35-0.36) |
| engine, 110M, CPU | 0.11 (0.11-0.11) | 0.09 (0.09-0.09) |
| `wavo`, v2 Q8_0, Vulkan | **0.55** (0.54-0.55) | **0.37** (0.36-0.39) |
| engine, v2 Q8_0, Vulkan | 0.81 (0.80-0.82) | 0.69 (0.67-0.71) |
| engine, 110M, Vulkan | 0.24 (0.24-0.24) | 0.22 (0.22-0.22) |

### Memory

One process per row after the 11 s clip five times, 8 threads on the CPU, MiB, Python and numpy included. "Resident
private" is `uss`. GPU memory is Windows' own per-process counter.

| | resident private | private bytes | working set | GPU, dedicated | GPU, shared |
|---|---|---|---|---|---|
| `wavo`, v2 Q8_0, CPU | **696** | 699 | 707 | | |
| engine, v2 Q8_0, CPU | **385** | 397 | 1,104 | | |
| engine, v2 Q4_K_M, CPU | 383 | 397 | 862 | | |
| engine, 110M Q8_0, CPU | 130 | 144 | 286 | | |
| ONNX Runtime, v2, new export, CPU | 909 | 1,763 | 935 | | |
| ONNX Runtime, v2, old export, CPU | 876 | 1,765 | 901 | | |
| `wavo`, v2 Q8_0, Vulkan | 63 | 848 | 92 | **774** | 6 |
| engine, v2 Q8_0, Vulkan | 85 | 1,070 | 116 | **755** | 3 |
| engine, v2 Q4_K_M, Vulkan | 85 | 846 | 117 | 531 | 3 |
| engine, 110M Q8_0, Vulkan | 70 | 281 | 101 | 210 | 3 |

- **On this unified-memory machine both put the model in the GPU's dedicated carve-out**, not in shared
  memory, so it does not come out of the 64 GB Windows sees. On a machine with a small carve-out it would.
- After clips up to 57 s: `wavo` 806 MiB of GPU memory, engine 777, Q4_K_M 553, 110M 226. The engine's growth
  on beast's 4090 (to 1.6 GB and more) did not happen here.
- After clips up to 34 s on the CPU: `wavo` 700 to 724 resident private, engine 393, ONNX Runtime 1,532 to 1,558.

### One process with `llama.cpp`

All with the 15M-parameter toy model, each output compared with its single-threaded one.

- **`llama-cpp-python` 0.3.38 and `wavo`, both on Vulkan on the Radeon**: speech first and cleanup first both
  worked, then 50 runs each at once, all 100 matching.
- **`llama-cpp-2` 0.1.161 linked into one Rust program with `wavo`**: same result, but `llama.cpp` was on the
  **CPU**. Its Vulkan build needs the Vulkan SDK, which is not on this machine and was not installed. So `llama-cpp-2`
  and `wavo` sharing the GPU was not tested.

### Binary size and build time

As in the pure-Rust note: a program that loads a model and transcribes a WAV file, over an empty one (143 KiB).
One clean build each, crates already downloaded, rustc 1.99.0.

| | added to the binary | clean build |
|---|---|---|
| `wavo` (CPU, Vulkan, DX12) | 7.8 MiB | 140 s |
| `transcribe-cpp` crate (CPU only) | 4.0 MiB | 42 s |

Sizes agree with beast (7.5 and 3.9). Build times are the other way round there (50 and 99 s). One build
each on a machine in use, so take the order as open.

### What failed or was refused

| | |
|---|---|
| `wavo` on DX12 | fails at load, shader compile error X3663 |
| `wavo` with v2 Q4_K_M | refused: "tensor enc.pre_encode.out.weight is Q4_K: wavo reads F32, F16 and Q8_0" |
| `wavo` with the 110M model | refused: "stt.frontend.num_mels is 80, only [128] supported" |
| `WAVO_KERNELS=matrix8` on the Radeon | refused: "Matrix8 can't run on AMD Radeon(TM) 8060S Graphics" |

No wrong text was seen.

### What this changes

| Claim | Here |
|---|---|
| `wavo` is 2.4 to 3.4 times faster than the engine on beast's CPU at 8 threads | **Confirmed**: 2.4 to 3.3 |
| `wavo` beats ONNX Runtime in every cell | **Contradicted** at 4 threads |
| Its lead leans on VNNI (q) | **Confirmed** |
| `wavo` is 1.6 times faster on Vulkan | **Reversed on this Radeon**: 1.3 to 2.0 times slower |
| DX12 fails on the 4090 | **Not only there** |
| About twice the engine's private memory | **Confirmed** on the CPU (1.8 times). On Vulkan the two are close |
| §1: the engine's ratio to ONNX Runtime, 2.0 to 3.4 | **Up to 3.7** at 4 threads with throttling off |

**Not measured:** Cadent's own memory (not running); `llama-cpp-2` on Vulkan; DirectML, which was not part of this run; a
real cleanup model; an idle machine; other AMD GPUs or drivers.

### Commands for the re-run

Git Bash, from an empty scratch directory. `$REPO` is a checkout that has all three notes. The scripts come out of
the beast and pure-Rust notes, then this note's are laid over them. One timed process at a time.

What differs from beast: the installed rustc 1.99.0 instead of a private 1.101.0, with only `CARGO_HOME` in the
scratch directory; clip 08 (33.7 s) added; GPU memory from Windows' counters, as `nvidia-smi` does not
exist here; CMake, Ninja and libclang from PyPI; the coexistence program built without CUDA.

```sh
REPO=/c/path/to/cadent
mkdir -p scripts parts models audio logs crates bench-rs
cat > extract.py <<'X'
import re, sys
from pathlib import Path
for f, pre in (("transcribe-cpp-bench-beast", "scripts/"), ("pure-rust-speech-engines", ""), ("transcribe-cpp-bench-minibeast", None)):
    text = (Path(sys.argv[1])/f"docs/research/{f}.md").read_text(encoding="utf-8")
    for name, body in re.findall(r"\*\*`([\w/.]+)`\*\*\n\n```\w*\n(.*?)\n```", text, re.S):
        if pre is None and "/" not in name: continue
        p = Path(name if "/" in name else pre + name); p.write_text(body + "\n", encoding="utf-8", newline="\n")
X
python extract.py "$REPO"
sed -i 's/clips(\["03", "jfk", "06"\])/clips(["03", "jfk", "06", "08"])/; s/name=name + (/name=name + ("-portable" if "wavo" in name and os.environ.get("WAVO_KERNELS") else "") + (/' scripts/rerun.py

export CARGO_HOME=$(pwd -W)/cargo-home
uv venv --python 3.12 venv
uv pip install --python venv/Scripts/python.exe numpy==2.6.0 huggingface_hub psutil transcribe-cpp==0.6.0 \
    onnx-asr==0.13.0 onnxruntime==1.32.0 faster-whisper==1.2.1 ctranslate2==4.9.5 av==18.0.0 pyarrow pywin32 platformdirs
uv venv --python 3.12 venv-llama
uv pip install --python venv-llama/Scripts/python.exe numpy psutil llama-cpp-python==0.3.38 libclang==18.1.1 \
    cmake ninja --only-binary llama-cpp-python --index-strategy unsafe-best-match \
    --extra-index-url https://abetlen.github.io/llama-cpp-python/whl/vulkan
P=venv/Scripts/python.exe
$P scripts/fetch.py; $P scripts/wer_prep.py "$REPO"
$P "$REPO/scripts/bench_cpu_stt.py" --make-set audio
curl -fL -o audio/jfk.wav https://raw.githubusercontent.com/handy-computer/transcribe.cpp/v0.6.0/samples/jfk.wav
curl -fL https://static.crates.io/crates/wavo/wavo-0.11.1.crate | tar xz -C crates
cp -r crates/wavo-0.11.1 crates/wavo-threads
sed -i '262a\    let n = std::env::var("WAVO_BENCH_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(n);' \
    crates/wavo-threads/src/cpu/mod.rs
bash scripts/mkcrates.sh; (cd bench-rs/wavo-c && cargo build --release)

$P scripts/smoke.py wavo v2-q8 gpu                          # v2-q4 cpu, 110m-q8 cpu: refused
WGPU_BACKEND=dx12 $P scripts/smoke.py wavo v2-q8 gpu        # fails
QOS=eco $P scripts/swing.py none 40 ort                     # QOS high, asis; ort, eng, wavo
QOS=eco $P scripts/swing.py die2 8 ort,eng,wavo             # die1, smt
bash scripts/mb_rounds.sh                                   # about 40 minutes
$P -X utf8 scripts/tables.py
QOS=high $P scripts/mbgpu.py wavo v2-q8 gpu                 # tcpp v2-q8 vulkan, and the others
GGML_VK_DISABLE_COOPMAT=1 $P scripts/mbgpu.py tcpp v2-q8 vulkan
$P scripts/wer.py "$REPO" rust:wavo:gpu v2-q8               # rust:wavo:cpu; cpu, vulkan; ort-cpu v2-int8
$P scripts/rloads.py wavo:v2-q8:cpu tcpp:v2-q8:cpu tcpp:110m-q8:cpu wavo:v2-q8:gpu tcpp:v2-q8:vulkan tcpp:110m-q8:vulkan
$P scripts/mbmem.py wavo:v2-q8:gpu                          # wavo:v2-q8:cpu, tcpp:v2-q8:vulkan, ort
venv-llama/Scripts/python.exe scripts/rcoexist.py ala -1    # and lal
export PATH=$PWD/venv-llama/Scripts:$PATH
for c in size-base size-wavo size-tcpp coexist; do (cd "bench-rs/$c" && cargo fetch); $P scripts/vc.py $c; done
bench-rs/coexist/target/release/coexist.exe ala audio/jfk.wav \
    models/parakeet-tdt-0.6b-v2-gguf/parakeet-tdt-0.6b-v2-Q8_0.gguf models/models/tinyllamas/stories15M-q4_0.gguf 0   # and lal
```

**`scripts/swing.py`**

```python
import sys
from common import *
pin, n, specs = sys.argv[1], int(sys.argv[2]), sys.argv[3].split(",")
PINS = {"none": None, "die1": [0,2,4,6], "smt": [0,1,2,3], "die2": [16,18,20,22]}
if PINS[pin]: psutil.Process().cpu_affinity(PINS[pin])
a = wav(ROOT/"audio/jfk.wav"); T = 4
E = {s: ort_v2(threads=T) if s == "ort" else rust("wavo", "v2-q8", "cpu", T) if s == "wavo" else engine("v2-q8", "cpu", T) for s in specs}
for s in E: E[s][1](a)
D = {s: [] for s in E}; B = {s: [0, 0, 0] for s in E}
for _ in range(n):
    for s in E:
        p0 = psutil.cpu_times(percpu=True); d, _x = timed(E[s][1], a); p1 = psutil.cpu_times(percpu=True)
        b = [y.user+y.system-x.user-x.system for x, y in zip(p0, p1)]
        D[s].append(d); B[s][0] += d; B[s][1] += sum(b[:16]); B[s][2] += sum(b[16:])
k = max(1, n//4)
print(f"{os.environ.get('QOS','asis'):4} {pin:4}", " | ".join(f"{s} min {min(D[s]):.3f} med {st.median(D[s]):.3f} max {max(D[s]):.3f} first{k} {st.median(D[s][:k]):.3f} last{k} {st.median(D[s][-k:]):.3f} busy die1 {B[s][1]/B[s][0]:.1f} die2 {B[s][2]/B[s][0]:.1f}" for s in E), flush=True)
```

**`scripts/mb_rounds.sh`**

```sh
P=venv/Scripts/python
for r in 1 2 3; do for t in 4 8 0; do for q in high asis; do export QOS=$q
  for n in wavo:v2-q8 v2-q8 v2-q4 110m-q8 ort-v2-int8; do $P scripts/rerun.py $n $t 5 2>/dev/null; done
  ONNX_DIR=parakeet-old $P scripts/rerun.py ort-v2-int8 $t 5 2>/dev/null
  WAVO_KERNELS=portable $P scripts/rerun.py wavo:v2-q8 $t 5 2>/dev/null
done; done; done >> logs/cpu.jsonl
for r in 1 2; do for t in 4 8 0; do for q in high asis; do export QOS=$q
  for n in wavo:whisper-small.en-q8 whisper-small.en-q8 fw-distil-small.en; do $P scripts/rerun.py $n $t 3 2>/dev/null; done
done; done; done >> logs/whisper.jsonl
```

**`scripts/tables.py`**

```python
import json, statistics as st, collections
D = collections.defaultdict(lambda: collections.defaultdict(list)); O = []
for f in ("cpu", "whisper"):
    for l in open(f"logs/{f}.jsonl"):
        r = json.loads(l); O.append(r["others_pct"])
        for c, v in r["s"].items(): D[r["threads"], r["name"], r["qos"]][c] += v
g = lambda x: f"{x:.2f}" if x >= 1 else f"{x:.3f}"
def cell(v): v = sorted(v); return f"{g(v[0])} / **{g(st.median(v))}** / {g(v[int(.95*(len(v)-1)+.5)])}"
N = {"wavo:v2-q8": "`wavo`, v2 Q8_0", "v2-q8": "engine, v2 Q8_0", "v2-q4": "engine, v2 Q4_K_M", "110m-q8": "engine, 110M Q8_0", "ort-v2-int8": "ONNX Runtime, v2, new", "ort-v2-int8-old": "ONNX Runtime, v2, old",
     "wavo:v2-q8-portable": "`wavo`, v2 Q8_0, VNNI off", "wavo:whisper-small.en-q8": "`wavo`, `whisper-small.en`", "whisper-small.en-q8": "engine, `whisper-small.en`", "fw-distil-small.en": "faster-whisper, `distil-small.en`"}
C = ("03", "jfk", "06", "08")
def T(q):
    print("| threads | | 3.5 s | 11.0 s | 19.1 s | 33.7 s |\n|---|---|---|---|---|---|")
    for t in (4, 8, 0):
        for n in N: print(f"| {t or 'default'} | {N[n]} |", " | ".join(cell(D[t, n, q][c]) for c in C), "|")
F = {(4,"ort-v2-int8"):(.101,.246,.778),(4,"v2-q8"):(.208,.567,1.814),(4,"v2-q4"):(.143,.385,1.321),(4,"110m-q8"):(.056,.158,.569),(4,"ort-v2-int8-old"):(.144,.287,.819),
     (8,"ort-v2-int8"):(.085,.178,.603),(8,"v2-q8"):(.141,.372,1.224),(8,"v2-q4"):(.104,.268,.869),(8,"110m-q8"):(.044,.115,.373),(8,"ort-v2-int8-old"):(.128,.240,.638),
     (4,"fw-distil-small.en"):(.99,1.01,4.41),(4,"whisper-small.en-q8"):(1.26,1.47,3.70),(8,"fw-distil-small.en"):(1.25,1.27,5.87),(8,"whisper-small.en-q8"):(1.07,1.19,2.98)}
print("others", min(O), st.median(O), max(O)); print("@FIRST")
print("| threads | | first run | re-run, throttling off | re-run, as is | first run stood? |\n|---|---|---|---|---|---|")
for (t, n), f in sorted(F.items(), key=lambda x: x[0][0]):
    a, b = ([st.median(D[t, n, q][c]) for c in ("03","jfk","08")] for q in ("high", "asis")); r = [x/y for x, y in zip(a, f)]
    ok = all(.85 <= x <= 1.15 for x in r)
    print(f"| {t} | {N[n]} |", " / ".join(map(g, f)), "|", " / ".join(map(g, a)), "|", " / ".join(map(g, b)), "|", ("**yes**" if ok else "**no**") + ": " + " / ".join(f"{x:.2f}" for x in r), "|")
print("@OFF"); T("high"); print("@ASIS"); T("asis"); print("@END")
for q in ("high", "asis"):
    for t in (4, 8, 0):
        w = [st.median(D[t, "wavo:v2-q8", q][c]) for c in C]
        print(q, t, *[(n, [round(st.median(D[t, n, q][c])/x, 2) for c, x in zip(C, w)]) for n in ("v2-q8", "v2-q4", "110m-q8", "ort-v2-int8", "ort-v2-int8-old", "wavo:v2-q8-portable")])
```

**`scripts/gpumem.py`**

```python
import os, re, subprocess
def gpumem(pid=None):
    """MiB of GPU memory Windows charges to one process: dedicated carve-out and shared system memory."""
    p = f"gpu process memory(pid_{pid or os.getpid()}_*)"
    c = f"(Get-Counter '\\{p}\\dedicated usage','\\{p}\\shared usage' -ErrorAction SilentlyContinue).CounterSamples | % {{ $_.Path + '=' + $_.CookedValue }}"
    o = subprocess.run(["powershell", "-NoProfile", "-Command", c], capture_output=True, text=True).stdout.lower()
    return {k: round(sum(float(v) for v in re.findall(k + r" usage=([\d.e+]+)", o))/2**20) for k in ("dedicated", "shared")}
```

**`scripts/mbgpu.py`**

```python
import sys
from common import *
from gpumem import gpumem
lib, model, kind = sys.argv[1:4]
cl = clips(["00"] + [f"{i:02d}" for i in range(1, 11)]); warm = cl.pop("00")
t = time.perf_counter()
o, f = engine(model, kind) if lib == "tcpp" else rust(lib, model, kind)
load = time.perf_counter() - t; w = timed(f, warm)[0]
first = {c: round(timed(f, a)[0], 4) for c, a in cl.items()}
rep = {c: [round(timed(f, a)[0], 4) for _ in range(4)] for c, a in cl.items()}
x = [round(timed(f, cl["04"])[0], 4) for _ in range(15)]
print(json.dumps(dict(name=f"{lib}:{model}:{kind}", qos=os.environ.get("QOS", "asis"), load=round(load, 3), warm=round(w, 4), first=first, rep=rep, x=x, gpu=gpumem(), mem=mem())), flush=True)
```

**`scripts/mbmem.py`**

```python
"""Memory of one freshly loaded model after five 11 s clips. spec: wavo:v2-q8:cpu | tcpp:v2-q8:vulkan | ort"""
import sys
from common import *
from gpumem import gpumem
spec = sys.argv[1]; p = spec.split(":")
o, f = ort_v2(threads=8) if spec == "ort" else engine(p[1], p[2], 8) if p[0] == "tcpp" else rust(p[0], p[1], p[2], 8 if p[2] == "cpu" else 0)
a = wav(ROOT/"audio/jfk.wav")
for _ in range(5): f(a)
print("MEM", spec, os.environ.get("ONNX_DIR", ""), mem(), gpumem() if p[-1] in ("gpu", "vulkan") else "", flush=True)
```

**`scripts/vc.py`**

```python
"""vc.py <crate>: clean release build inside the MSVC environment, timed; prints the binary's size."""
import os, shutil, subprocess, sys, time
from pathlib import Path
R = Path(__file__).resolve().parents[1]; c = sys.argv[1]; d = R/"bench-rs"/c
v = r"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
o = subprocess.run(f'"{v}" >nul && set', shell=True, capture_output=True, text=True).stdout
env = dict(l.split("=", 1) for l in o.splitlines() if "=" in l and l[0] != "=")
env |= {"LIBCLANG_PATH": str(R/"venv-llama/Lib/site-packages/clang/native"), "CMAKE_GENERATOR": "Ninja"}
if (d/"target").exists(): shutil.rmtree(d/"target")
t = time.perf_counter(); r = subprocess.run(["cargo", "build", "--release"], cwd=d, env=env, capture_output=True, text=True)
x = d/f"target/release/{c}.exe"
print(c, "exit", r.returncode, f"{time.perf_counter()-t:.0f} s", x.stat().st_size if x.exists() else r.stderr[-900:], flush=True)
```

## 1. CPU: Parakeet v2 (question 6)

**Yes, the engine really is slower.** Parakeet v2 at Q8_0 takes 2.0 to 2.3 times as long as ONNX
Runtime's int8 at the 11 s and 34 s lengths in the table below, and up to 3.4 times in other runs on
the same cores (1.92 s against 0.57 s at 34 s and 4 threads, in the export comparison further down,
pinned the same way). At Q4_K_M it is 1.4 to 1.7 times. Against the old
export the Q8_0 gap is 1.6 to 2.3 times at those lengths. The 110M model is faster than ONNX
Runtime's v2.

All four models in one process, alternating, five rounds, pinned to one logical CPU per physical
core on the first die. Seconds, median (best):

| clip | threads | ONNX Runtime v2 int8 | engine v2 Q8_0 | engine v2 Q4_K_M | engine 110M Q8_0 |
|---|---|---|---|---|---|
| 3.5 s | 4 | 0.101 (0.090) | 0.208 (0.186) | 0.143 (0.128) | 0.056 (0.051) |
| 11.0 s | 4 | **0.246** (0.230) | **0.567** (0.548) | **0.385** (0.371) | **0.158** (0.156) |
| 33.7 s | 4 | 0.778 (0.740) | 1.814 (1.800) | 1.321 (1.254) | 0.569 (0.547) |
| 3.5 s | 8 | 0.085 (0.075) | 0.141 (0.125) | 0.104 (0.100) | 0.044 (0.039) |
| 11.0 s | 8 | **0.178** (0.164) | **0.372** (0.350) | **0.268** (0.258) | **0.115** (0.104) |
| 33.7 s | 8 | 0.603 (0.536) | 1.224 (1.157) | 0.869 (0.811) | 0.373 (0.354) |

First pass over the ten clips, same pinning (n = 1 per clip, median over clips):

| threads | ONNX Runtime v2 int8 | engine v2 Q8_0 | engine v2 Q4_K_M | engine 110M Q8_0 |
|---|---|---|---|---|
| 4 | 0.332 s | 0.824 s | 0.542 s | 0.230 s |
| 8 | 0.249 s | 0.565 s | 0.397 s | 0.171 s |

### Thread placement moves these numbers by up to 2 times

(The 2026-12-29 re-run above traces the 2.1 to 3.4 range to Windows' throttling. The 5.1 is still
unexplained, and is not throttling.)

`pair.py` as §8 has it, with no pinning, gave two different answers within a quarter of an hour. 11 s clip, 4
threads, medians:

| | ONNX Runtime v2 | engine v2 Q8_0 | ratio |
|---|---|---|---|
| unpinned, first run | 0.173 s | 0.595 s | 3.4 |
| unpinned, about ten minutes later, two runs | 0.266, 0.274 s | 0.586, 0.587 s | 2.2, 2.1 |
| pinned, 4 physical cores, die 1 (two runs) | 0.238, 0.247 s | 0.561, 0.624 s | 2.4, 2.5 |
| pinned, 2 cores and their SMT siblings (two runs) | 0.374, 0.365 s | 1.000, 0.920 s | 2.7, 2.5 |
| pinned, 4 physical cores, die 2 (two runs) | 0.369, 0.251 s | 1.236, 1.271 s | 3.3, 5.1 |

ONNX Runtime 1.32 alone gave medians from 0.173 to 0.348 s for that clip, unpinned at 4 threads.
Logical CPUs 16 and up (taken to be the second die) were much worse for the engine; why was not
established. AMD's power service
(`amdpmfservice.exe`) reapplied its policy about 1,000 times in the hour, so clocks may have been
moving too. At 11 s and 34 s **no configuration had the engine ahead or level**, which is why the direction is safe and the exact
ratio is not.

Two suspicions that did not hold up: ONNX Runtime 1.24.4 was no slower than 1.32.0 when the two
ran close together early on (0.161 against 0.183 s), and a clip length ONNX Runtime had not seen
costs nothing extra on the CPU (0.159 s on first sight, 0.166 s after, eight lengths).

### The new export is faster on the CPU

Same process, alternating, five rounds, pinned as in the first table; median (best):

| clip | threads | ONNX Runtime, new | ONNX Runtime, old | engine v2 Q8_0 |
|---|---|---|---|---|
| 3.5 s | 4 | 0.136 (0.078) | 0.144 (0.124) | 0.226 (0.202) |
| 11.0 s | 4 | 0.213 (0.170) | 0.287 (0.253) | 0.604 (0.567) |
| 33.7 s | 4 | 0.573 (0.548) | 0.819 (0.814) | 1.922 (1.838) |
| 3.5 s | 8 | 0.134 (0.108) | 0.128 (0.072) | 0.135 (0.132) |
| 11.0 s | 8 | 0.195 (0.165) | 0.240 (0.204) | 0.389 (0.381) |
| 33.7 s | 8 | 0.552 (0.535) | 0.638 (0.631) | 1.288 (1.205) |

The one level result is 3.5 s at 8 threads.

### Memory

One process per row, after the 11 s clip six times at 4 threads (`psutil.memory_full_info()`; each
includes Python and numpy). USS is memory only this process maps; private bytes is what it has
committed.

| | working set (`rss`) | USS | private bytes |
|---|---|---|---|
| ONNX Runtime 1.32, v2 int8 | 938 MiB | **913 MiB** | 1,753 MiB |
| engine, v2 Q8_0 | 1,105 MiB | **387 MiB** | 400 MiB |
| engine, v2 Q4_K_M | 862 MiB | 385 MiB | 399 MiB |
| engine, 110M Q8_0 | 286 MiB | 130 MiB | 145 MiB |

### Beside the earlier numbers for this chip

`linux-parakeet-cpu-bench.md` §2 emulated a 4-core box by pinning to logical CPUs 0 to 7 with 4
threads. The same pin here, ONNX Runtime v2. That note used the old export and this run the new one, which accounts for much of
the difference:

| clip | that note | here | engine v2 Q8_0 here, same pin |
|---|---|---|---|
| 9.3 s | 0.43 s | 0.32 s | 0.56 s |
| 11.8 s | 0.54 s | 0.39 s | 0.82 s |
| 19.1 s | 0.84 s | 0.64 s | 1.23 s |

### Whisper on the CPU

`distil-small.en` through faster-whisper (int8, beam 5, VAD) against `whisper-small.en` Q8_0 on
the engine. Alternating, three rounds, unpinned; median (best):

| clip | threads | faster-whisper `distil-small.en` | engine `whisper-small.en` |
|---|---|---|---|
| 3.5 s | 4 | 0.99 (0.99) | 1.26 (1.24) |
| 11.0 s | 4 | 1.01 (0.98) | 1.47 (1.40) |
| 33.7 s | 4 | 4.41 (4.29) | 3.70 (3.48) |
| 3.5 s | 8 | 1.25 (0.89) | 1.07 (1.02) |
| 11.0 s | 8 | 1.27 (0.92) | 1.19 (1.19) |
| 33.7 s | 8 | 5.87 (5.42) | 2.98 (2.92) |

Near level on short clips; the engine is ahead on the long one. `distil-small.en` also dropped
text: 78 characters against 108 on the 11 s clip and about 400 against 534 on the 33.7 s one.

## 2. Vulkan against DirectML on the Radeon (question 5, AMD half; question 2 for Vulkan)

**The engine on Vulkan is 5 to 10 times faster than ONNX Runtime on DirectML here**, and does not
slow down when clip lengths vary. DirectML is the old export: the new one does not run (below).

All four in one process, alternating. The short set is `bench_parakeet.py`'s eight lengths (3.0 to
5.87 s, cut from one clip), four rounds; the long set is eight separate clips of 3.5 to 56.9 s, two
rounds. Median over clips:

| | DirectML, v2 int8 (old) | Vulkan, v2 Q8_0 | Vulkan, v2 Q4_K_M | Vulkan, 110M Q8_0 |
|---|---|---|---|---|
| eight short lengths, first sight of each | 0.433 s | 0.044 s | 0.043 s | 0.026 s |
| the same lengths, seen before | 0.414 s | 0.043 s | 0.042 s | 0.024 s |
| eight long clips | 0.627 s | 0.117 s | 0.117 s | 0.066 s |
| of which 11.8 s | 0.502 s | 0.078 s | 0.078 s | 0.044 s |
| of which 56.9 s | 1.517 s | 0.304 s | 0.297 s | 0.158 s |
| one 9.3 s clip, ten times (separate processes, two runs) | 0.170, 0.196 s | 0.076, 0.069 s | 0.076, 0.072 s | 0.038, 0.038 s |
| first run after load (3.5 s clip) | 0.504 s | 0.057 s | 0.046 s | 0.027 s |

- **DirectML's length cost is real here, and is not only about new lengths.** Repeating the clip
  the session first ran gives 0.17 to 0.20 s. The same 9.3 s clip in a session first run on a
  different length stays at 0.46 to 0.84 s however often it repeats, and lengths already seen are as
  slow as new ones. That matches `parakeet-runtime.md` §4: the first inference fixes the plan.
- **ggml's Vulkan has no such cost**: first sight and repeat are the same.
- **What Vulkan does have is a one-off shader build.** The first Vulkan run ever on this machine took
  2.68 s for a 3.5 s clip; the next process took 0.08 s. The first Q4_K_M and 110M processes paid
  0.2 to 0.4 s, and a few new lengths in the first processes 0.4 to 0.7 s. None of it came back in
  the second pass. Presumably it returns after a driver update; that was not tested.
- **DirectML drifted by up to 2 times between passes** (long set alone: 1.23 s, then 0.77 s). The
  table is the interleaved run. Vulkan's own passes were 0.148 and 0.124 s for v2 Q8_0.
- **DirectML is slower here than the same model on this machine's CPU** for short clips: 0.42 s
  against 0.16 s (ONNX Runtime 1.32, new export, 4 threads, same eight lengths, separate run).
  Cadent's `auto` tries DirectML first.
- **Memory**, one process each after the short set: DirectML 1,194 and 1,204 MiB private (USS 353
  and 373); Vulkan v2 Q8_0 907 to 1,062 (USS 90 to 138), Q4_K_M 775 and 798, 110M 288 and 353.
- **Accuracy was only checked for agreement.** Over the eleven clips Vulkan's text is identical to
  the engine's CPU text for all three models, and DirectML differs from ONNX Runtime's CPU text by
  one word.

### The current Parakeet v2 export fails on DirectML

With `onnxruntime-directml` 1.24.4, the new export (`13288b36`) builds a session and then fails its
first encode, on speech and on silence, with default options, with the memory pattern off and with
basic graph optimisation:

```
RUNTIME_EXCEPTION : Non-zero status code returned while running Reshape node. Name:'node_view'
... MLOperatorAuthorImpl.cpp(2597) ... 8007023E
```

The old export (`5ac8d5d6`) works in the same environment, on the same driver. `cadent/stt.py`
fetches this repository with no pinned revision, so by reading the code a fresh install on a machine
like this one would fail its DirectML probe and fall back to the CPU. That was not run through
Cadent, and only this GPU was tried. The installed Cadent has the old files on disk.

## 3. Load time (question 11)

Seconds from starting the load to the end of a first 3.5 s transcription; median of three processes
(range), 4 threads, import time excluded. "Cold" evicts the model files from the Windows file cache
first; the check at the end showed 1 to 5 MB read from disk warm and 732 to 735 MB evicted. The
runtime's own DLLs stayed cached. ONNX Runtime rows are the old export and include Cadent's
probe-then-discard second session.

| | cold | warm |
|---|---|---|
| engine, CPU, v2 Q8_0 | 0.56 (0.53-0.63) | 0.48 (0.46-0.62) |
| engine, CPU, 110M | 0.13 (0.13-0.16) | 0.12 (0.12-0.17) |
| engine, Vulkan, v2 Q8_0 | 0.74 (0.69-0.84) | 0.71 (0.64-1.04) |
| engine, Vulkan, 110M | 0.22 (0.22-0.25) | 0.23 (0.19-0.33) |
| ONNX Runtime, CPU, v2 int8 | 2.95 (2.57-2.98) | 3.22 (2.62-3.97) |
| ONNX Runtime, DirectML, v2 int8 | 7.57 (7.17-10.12) | 7.76 (7.51-12.51) |

The first Vulkan load ever, shaders included, was 3.75 s. On this machine's SSD the file cache hardly
matters: reading 730 MB took 0.23 s from disk and 0.11 to 0.17 s from memory.

## 4. Windows footprint (language note §9, rows 1 and 2)

**Row 1 was not measured.** Cadent 0.6.0 is installed but was not running, and it was not started.

**Row 2, from the installed 0.6.0 tree, not 0.7.0.** The 0.6.0 installer is 112,046,576 bytes and
the 0.7.0 one 112,053,120, so the split should carry over. LZMA is preset 6 over each group:

| Component | Unpacked | Share | LZMA |
|---|---|---|---|
| Qt and PySide6 | 93.1 MiB | 21% | 24.7 MiB |
| ONNX Runtime (with DirectML) and `onnx_asr` | 69.7 MiB | 16% | 18.5 MiB |
| CTranslate2, `tokenizers`, faster-whisper | 67.5 MiB | 15% | 13.1 MiB |
| PyAV (FFmpeg) | 66.5 MiB | 15% | 18.5 MiB |
| `llama_cpp` (Vulkan) | 55.0 MiB | 12% | 6.5 MiB |
| Python: interpreter, standard library, `Cadent.exe` | 41.1 MiB | 9% | 18.9 MiB |
| numpy | 26.2 MiB | 6% | 5.1 MiB |
| Everything else | 17.0 MiB | 4% | 4.4 MiB |
| Uninstaller | 4.5 MiB | 1% | 1.3 MiB |
| **Total** | **440.5 MiB** | | **110.8 MiB** (the installer is 106.9) |

The speech runtimes are 203.7 MiB of the 440.5 (46%) and about 50 MiB compressed.

## What this changes

| Claim in the two notes | Here | |
|---|---|---|
| Parakeet v2 is 1.3 to 1.9 times slower than ONNX Runtime on a CPU | 2.0 to 3.4 times at Q8_0 and 1.4 to 1.7 at Q4_K_M, pinned to the first die, 11 and 34 s | **Confirmed, and wider.** It was not q's load |
| The 110M model is 2.4 times faster than ONNX Runtime's v2 | 1.4 to 1.9 times, pinned | Direction confirmed, margin smaller |
| `whisper-small.en` takes about twice as long as `distil-small.en` on a CPU | 0.5 to 1.5 times, by length and threads | **Contradicted** on this CPU |
| The engine holds a third of ONNX Runtime's private memory for v2 (393 against 1,130 MiB) | USS 387 against 913 MiB; private bytes 400 against 1,753 | Confirmed |
| Vulkan against DirectML: unmeasured | 5 to 10 times faster on this Radeon | New, in the engine's favour |
| Whether ggml has a first-length cost: unmeasured | None on Vulkan; one shader build per machine | New, in its favour |
| Whether an idle model can be unloaded and reloaded: open | 0.7 s for v2 on Vulkan, 0.6 s on CPU, 0.2 s or less for the 110M | New; plausible |
| The speech runtimes are 48% of the macOS app | 46% of the Windows one | Confirmed |

The CPU loss is real but small in absolute terms here: v2 Q8_0 takes 0.57 s for 11 s of speech at 4
threads. On a slower CPU with no usable GPU it would matter more. This is one integrated GPU and
says nothing about a discrete AMD card.

**Not done.** Cadent's running memory and CPU (it was not running); the 0.7.0 installer itself;
DirectML on the new ONNX export (it fails); an ONNX Runtime counterpart for the 110M model (none was
looked for); any word error rate; a properly idle machine.

## Commands

Scratch directory outside the repository, Python run with `-I`. The scripts sit one directory
below it, shown here as `scripts/`, because each finds its inputs from
`Path(__file__).parents[1]`:

```
<scratch>/
  cpu/  dml/            the two environments
  scripts/              bench.py, load.py, dmltest.py, evict.py, size.py
  clips/                01.wav to 10.wav, written by --make-set below
  jfk/jfk.wav           the engine's samples/jfk.wav
  models/v2/            parakeet-tdt-0.6b-v2-Q8_0.gguf and -Q4_K_M.gguf
  models/110m/          parakeet-tdt_ctc-110m-Q8_0.gguf
  models/small/         whisper-small.en-Q8_0.gguf
  models/distil/        Systran/faster-distil-whisper-small.en
  models/v2-onnx/       the new ONNX export
  models/v2-onnx-old/   the old ONNX export
```

Commands are run from the scratch directory.

```sh
uv venv --python 3.12 cpu
uv pip install --python cpu/Scripts/python.exe transcribe-cpp numpy huggingface_hub \
    "onnx-asr>=0.13" onnxruntime faster-whisper psutil pywin32
uv venv --python 3.12 dml
uv pip install --python dml/Scripts/python.exe transcribe-cpp numpy huggingface_hub \
    "onnx-asr>=0.13" onnxruntime-directml psutil
cpu/Scripts/python.exe <repo>/scripts/bench_cpu_stt.py --make-set clips
```

Models by `snapshot_download`, at these revisions: `handy-computer/parakeet-tdt-0.6b-v2-gguf`
`58239cf6`, `handy-computer/parakeet-tdt_ctc-110m-gguf` `1c3f0d53`,
`handy-computer/whisper-small.en-gguf` `ab86448a`, `Systran/faster-distil-whisper-small.en`
`ef77d905`, `istupakov/parakeet-tdt-0.6b-v2-onnx` `13288b36` (new) and `5ac8d5d6` (old).

```sh
L=04@3.00,04@3.41,04@3.82,04@4.23,04@4.64,04@5.05,04@5.46,04@5.87
ALL=ort:cpu\ tc:cpu:v2q8\ tc:cpu:v2q4\ tc:cpu:110m
GPU=ort:dml:old\ tc:vulkan:v2q8\ tc:vulkan:v2q4\ tc:vulkan:110m
# CPU, in the cpu environment; 8 threads used --pin 0,2,4,6,8,10,12,14
PY="cpu/Scripts/python.exe -I"
$PY scripts/bench.py x $ALL --threads 4 --pin 0,2,4,6 --clips 03,jfk,08 --rounds 5
$PY scripts/bench.py x $ALL --threads 4 --pin 0,2,4,6 --clips 01,02,03,04,05,06,07,08,09,10 --rounds 1
$PY scripts/bench.py x ort:cpu ort:cpu:old tc:cpu:v2q8 --threads 4 --pin 0,2,4,6 --clips 03,jfk,08 --rounds 5
$PY scripts/bench.py x fw:cpu tc:cpu:small --threads 4 --clips 03,jfk,08 --rounds 3
# GPU and the supporting scripts, in the dml environment
PY="dml/Scripts/python.exe -I"
$PY scripts/bench.py x $GPU --clips $L --rounds 4
$PY scripts/bench.py x $GPU --clips 03,04,05,06,07,08,09,10 --rounds 2
$PY scripts/bench.py x ort:dml:old --warm 04 --clips 04 --rounds 10
$PY scripts/load.py cold vulkan parakeet-tdt-0.6b-v2-Q8_0.gguf
$PY scripts/dmltest.py none speech
$PY scripts/evict.py <gguf>
$PY scripts/size.py "$LOCALAPPDATA/Programs/Cadent"
```

Everything `load.py`, `dmltest.py` and `evict.py` import is in both environments; only the
DirectML rows need `dml`, for its `onnxruntime-directml`. `size.py` uses the standard library
alone.

The first CPU runs were made before `--pin` took a list and before the CPU count and first-sight
lines were added to `bench.py`; the timing loop was otherwise the same.

**`bench.py`**

```python
"""bench.py {pair|set|repeat} --threads N --clips a.wav,b.wav --rounds R SPEC...
SPEC: ort:cpu | ort:dml | tc:cpu:v2q8 | tc:vulkan:110m | fw:cpu ..."""
import argparse, json, statistics as st, sys, time, wave
from pathlib import Path
import numpy as np, psutil

ROOT = Path(__file__).resolve().parents[1]; M = ROOT / "models"
GGUF = {"v2q8": M/"v2/parakeet-tdt-0.6b-v2-Q8_0.gguf", "v2q4": M/"v2/parakeet-tdt-0.6b-v2-Q4_K_M.gguf",
        "110m": M/"110m/parakeet-tdt_ctc-110m-Q8_0.gguf", "small": M/"small/whisper-small.en-Q8_0.gguf"}
EP = {"cpu": "CPUExecutionProvider", "dml": "DmlExecutionProvider"}

def clip(name):
    p = ROOT / ("jfk/jfk.wav" if name == "jfk" else f"clips/{name}.wav")
    with wave.open(str(p)) as w:
        assert (w.getframerate(), w.getnchannels(), w.getsampwidth()) == (16000, 1, 2)
        return np.frombuffer(w.readframes(w.getnframes()), np.int16).astype(np.float32) / 32768

def make(spec, threads):
    kind, dev, *rest = spec.split(":")
    if kind == "ort":
        import onnx_asr, onnxruntime as ort
        so = ort.SessionOptions(); so.intra_op_num_threads = threads
        def session():
            return onnx_asr.load_model("nemo-parakeet-tdt-0.6b-v2", path=str(M/("v2-onnx-old" if rest else "v2-onnx")),
                                       quantization="int8", providers=[EP[dev]], sess_options=so)
        m = session()
        if dev == "dml":
            m.recognize(np.zeros(1600, np.float32), sample_rate=16000); del m; m = session()
            got = [v.get_providers()[0] for v in vars(m.asr).values() if hasattr(v, "get_providers")]
            assert EP["dml"] in got, got
        return lambda a: m.recognize(a, sample_rate=16000)
    if kind == "fw":
        from faster_whisper import WhisperModel
        m = WhisperModel(str(M/"distil"), device="cpu", compute_type="int8", cpu_threads=threads)
        return lambda a: " ".join(s.text.strip() for s in m.transcribe(
            a, language="en", beam_size=5, vad_filter=True)[0])
    import transcribe_cpp as t
    m = t.Model(str(GGUF[rest[0]]), backend=dev); s = m.session(n_threads=threads)
    print("backend", m.backend, file=sys.stderr)
    return lambda a, _m=m: s.run(a).text

def timed(f, a):
    t0 = time.perf_counter(); text = f(a); return time.perf_counter() - t0, text

ap = argparse.ArgumentParser(); ap.add_argument("mode"); ap.add_argument("specs", nargs="+")
ap.add_argument("--threads", type=int, default=4); ap.add_argument("--clips", default="jfk")
ap.add_argument("--rounds", type=int, default=6); ap.add_argument("--warm", default="00")
ap.add_argument("--pin")
a = ap.parse_args(); me = psutil.Process()
if a.pin: me.cpu_affinity([int(x) for x in a.pin.split(",")])
clips = {}
for c in a.clips.split(","):
    base, _, cut = c.partition("@")
    clips[c] = clip(base)[: int(float(cut) * 16000)] if cut else clip(base)
fs, load, first = {}, {}, {}
for s in a.specs:
    t0 = time.perf_counter(); fs[s] = make(s, a.threads); load[s] = time.perf_counter() - t0
    if a.warm != "none": first[s] = timed(fs[s], clip(a.warm))[0]
c0, p0, w0 = psutil.cpu_times(), me.cpu_times(), time.perf_counter()
out, text, cpu = {}, {}, {}
for r in range(a.rounds):
    for cn, pcm in clips.items():
        for s, f in fs.items():
            time.sleep(0.1)
            q0 = sum(me.cpu_times()[:2]); dt, tx = timed(f, pcm); cpu[s] = cpu.get(s, 0) + sum(me.cpu_times()[:2]) - q0; out.setdefault((s, cn), []).append(dt); text[s, cn] = tx
c1, p1, wall = psutil.cpu_times(), me.cpu_times(), time.perf_counter() - w0
busy = sum(c1[i] - c0[i] for i in (0, 1)); own = sum(p1[:2]) - sum(p0[:2])
print(f"threads={a.threads} wall={wall:.0f}s other_load={(busy-own)/wall:.2f} logical CPUs")
for s in fs:
    print(f"{s}: load {load[s]:.2f} first {first.get(s, float('nan')):.3f}")
    for cn in clips:
        v = out[s, cn]
        print(f"  {cn:8} {len(clips[cn])/16000:5.1f}s best {min(v):.3f} median {st.median(v):.3f} max {max(v):.3f}  {text[s,cn][:70]!r} n={len(text[s,cn])}")
    m1 = [st.median(out[s, c]) for c in clips]
    if a.rounds > 1:
        nov = [out[s, c][0] for c in clips]; rep = [st.median(out[s, c][1:]) for c in clips]
        print(f"  first sight of each length: median {st.median(nov):.3f} ({min(nov):.3f}-{max(nov):.3f}); seen before: median {st.median(rep):.3f} ({min(rep):.3f}-{max(rep):.3f})")
    print(f"  cpus used {cpu[s]/sum(sum(out[s,c]) for c in clips):.1f}")
    print(f"  median over clips {st.median(m1):.3f}")
i = me.memory_full_info(); print(f"rss {i.rss>>20} uss {i.uss>>20} private {i.private>>20} MiB")
```

**`load.py`**

```python
"""load.py {cold|warm} backend gguf|ort : evict the model from the file cache, then time import, load, first and second run."""
import ctypes, psutil, sys, time, wave
from ctypes import wintypes as w
from pathlib import Path
mode, dev, model = sys.argv[1:]; R = Path(__file__).resolve().parents[1]
files = [p for p in ((R/"models/v2-onnx-old").iterdir() if model == "ort" else [next((R/"models").rglob(model))]) if p.is_file()]
def evict(p):
    k = ctypes.WinDLL("kernel32", use_last_error=True); k.CreateFileW.restype = w.HANDLE
    h = k.CreateFileW(str(p), 0x80000000, 7, None, 3, 0x20000000, None)
    assert h not in (None, w.HANDLE(-1).value), ctypes.get_last_error()
    k.CloseHandle(w.HANDLE(h))
if mode == "check":
    for label in ("warm", "evicted"):
        if label == "evicted": [evict(p) for p in files]
        t = time.perf_counter(); b = bytearray(1<<24); n = 0
        for p in files:
            with open(p, "rb", buffering=0) as f:
                while k := f.readinto(b): n += k
        print(label, f"{n/1e9/(time.perf_counter()-t):.1f} GB/s")
    sys.exit()
if mode == "cold": [evict(p) for p in files]
else: [p.read_bytes() for p in files]
import numpy as np
with wave.open(str(R/"clips/03.wav")) as f: pcm = np.frombuffer(f.readframes(f.getnframes()), np.int16).astype(np.float32)/32768
T = [time.perf_counter()]
if model == "ort":
    import onnx_asr, onnxruntime as ort; T.append(time.perf_counter())
    so = ort.SessionOptions(); so.intra_op_num_threads = 4
    ep = ["DmlExecutionProvider" if dev == "dml" else "CPUExecutionProvider"]
    mk = lambda: onnx_asr.load_model("nemo-parakeet-tdt-0.6b-v2", path=str(R/"models/v2-onnx-old"), quantization="int8", providers=ep, sess_options=so)
    m = mk(); m.recognize(np.zeros(1600, np.float32), sample_rate=16000); del m; m = mk()
    run = lambda: m.recognize(pcm, sample_rate=16000)
else:
    import transcribe_cpp as t; T.append(time.perf_counter())
    m = t.Model(str(files[0]), backend=dev); s = m.session(n_threads=4); run = lambda: s.run(pcm).text
T.append(time.perf_counter())
for _ in range(2): x = run(); T.append(time.perf_counter())
d = [b - a for a, b in zip(T, T[1:])]
print(f"{mode:4} {dev:6} {model:36} import {d[0]:.2f} load {d[1]:.2f} first {d[2]:.3f} load+first {d[1]+d[2]:.2f} second {d[3]:.3f} {x[:20]!r}")
```

**`dmltest.py`**

```python
import sys, time, wave, numpy as np, onnxruntime as ort, onnx_asr
from pathlib import Path
R = Path(__file__).resolve().parents[1]; kw = {}
opts, audio = sys.argv[1:3]
if opts != "none":
    so = ort.SessionOptions(); kw["sess_options"] = so
    if opts == "threads": so.intra_op_num_threads = 4
    if opts == "nomem": so.enable_mem_pattern = False
    if opts == "basic": so.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_BASIC
    if opts == "off": so.graph_optimization_level = ort.GraphOptimizationLevel.ORT_DISABLE_ALL
with wave.open(str(R/"clips/04.wav")) as f: pcm = np.frombuffer(f.readframes(f.getnframes()), np.int16).astype(np.float32)/32768
prov = [("DmlExecutionProvider", {"device_id": int(sys.argv[3])}) if len(sys.argv) > 3 else "DmlExecutionProvider"]
try:
    m = onnx_asr.load_model("nemo-parakeet-tdt-0.6b-v2", path=str(R/"models/v2-onnx"), quantization="int8", providers=prov, **kw)
    for _ in range(3):
        t = time.perf_counter(); x = m.recognize(np.zeros(1600, np.float32) if audio == "probe" else pcm, sample_rate=16000); print(sys.argv[1:], f"ok {time.perf_counter()-t:.3f}", repr(x[:40]))
except Exception as e: print(sys.argv[1:], "FAIL", str(e)[:170].replace("\n", " "), "...", str(e)[-90:].replace("\n"," "))
```

**`evict.py`**

```python
import ctypes, sys, time, psutil
from ctypes import wintypes as w
p = sys.argv[1]; b = bytearray(1 << 24)
def evict():
    k = ctypes.WinDLL("kernel32"); k.CreateFileW.restype = w.HANDLE
    k.CloseHandle(w.HANDLE(k.CreateFileW(p, 0x80000000, 7, None, 3, 0x20000000, None)))
for label in ("warm", "evicted", "warm", "evicted"):
    if label == "evicted": evict()
    d = psutil.disk_io_counters().read_bytes; t = time.perf_counter(); n = 0
    with open(p, "rb", buffering=0) as f:
        while k := f.readinto(b): n += k
    print(label, f"{n/1e6:.0f} MB in {time.perf_counter()-t:.2f} s, read from disk {(psutil.disk_io_counters().read_bytes-d)/1e6:.0f} MB")
```

**`size.py`**

```python
import lzma, sys, collections, datetime
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
R = Path(sys.argv[1]); I = R/"_internal"
G = {"PySide6":"Qt and PySide6","shiboken6":"Qt and PySide6","onnxruntime":"ONNX Runtime and onnx_asr","onnx_asr":"ONNX Runtime and onnx_asr",
 "av":"PyAV (FFmpeg)","av.libs":"PyAV (FFmpeg)","ctranslate2":"CTranslate2, tokenizers, faster-whisper","tokenizers":"CTranslate2, tokenizers, faster-whisper","faster_whisper":"CTranslate2, tokenizers, faster-whisper",
 "llama_cpp":"llama_cpp (Vulkan)","numpy":"numpy","numpy.libs":"numpy"}
def group(p):
    if p.parent == R: return "Python: interpreter, stdlib, Cadent.exe" if p.name == "Cadent.exe" else "(uninstaller)"
    top = p.relative_to(I).parts[0]
    if top in G: return G[top]
    if p.parent == I and p.suffix in (".dll",".pyd",".zip"): return "Python: interpreter, stdlib, Cadent.exe"
    return "Everything else"
def pack(a):
    g, ps = a; c = lzma.LZMACompressor(preset=6)
    return g, sum(len(c.compress(Path(p).read_bytes())) for p in ps) + len(c.flush())
if __name__ == "__main__":
    fs = collections.defaultdict(list); days = collections.defaultdict(int)
    for p in R.rglob("*"):
        if p.is_file(): fs[group(p)].append(str(p)); days[str(datetime.date.fromtimestamp(p.stat().st_mtime))] += p.stat().st_size
    print("bytes by file date", {k: f"{v>>20} MiB" for k, v in sorted(days.items())})
    size = {g: sum(Path(p).stat().st_size for p in v) for g, v in fs.items()}
    with ProcessPoolExecutor(8) as ex: z = dict(ex.map(pack, fs.items()))
    for g in sorted(size, key=size.get, reverse=True): print(f"{g:45} {size[g]/2**20:7.1f} {size[g]/sum(size.values()):5.0%} lzma {z[g]/2**20:6.1f}")
    print("total", f"{sum(size.values())/2**20:.1f} lzma {sum(z.values())/2**20:.1f}")
    for p in sorted((p for p in R.rglob('*') if p.is_file()), key=lambda p: -p.stat().st_size)[:16]: print(f"{p.stat().st_size/2**20:6.1f} {datetime.date.fromtimestamp(p.stat().st_mtime)} {p.relative_to(R)}")
```
