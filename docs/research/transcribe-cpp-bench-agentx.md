# transcribe.cpp on agentx: macOS, M1 Max (measured, 2026-12-28)

Measurements for the macOS half of the open questions in
[`transcribe-cpp-engine.md`](transcribe-cpp-engine.md) §9 ("the engine note") and
[`native-host-language.md`](native-host-language.md) §9 ("the language note"). Headlines:

- **Metal is faster than Cadent's CPU rungs on Cadent's own clips.** Parakeet v2 takes a median
  0.129 s on Metal against 0.285 s on ONNX Runtime as Cadent runs it (2.2 times) and 0.865 s for
  today's default `distil-small.en` (6.7 times). The 110M Parakeet takes 0.055 s.
- **Metal costs no accuracy.** Its error counts are within one of the CPU's.
- **The first run ever costs about 5 s**, once per app, and it happens inside `import
  transcribe_cpp`. There is no per-length cost.
- **Reloading is almost free.** v2 loads from a cold file and runs a clip in 0.15 s on Metal.
- **The process is small, the GPU's share is hidden.** 161 MiB of footprint against ONNX Runtime's
  1,401, plus about 0.6 GiB wired for the GPU that no per-process figure shows. ggml releases that
  by itself after about four idle minutes.
- **`wavo`, a pure-Rust engine, was added on 2026-12-29** and has [its own
  section](#wavo-on-this-mac-2026-12-29). It is level with the engine on Metal and slower after a
  pause.
- **On this CPU the engine is slower than ONNX Runtime**, at equal threads and at defaults, and
  Q8_0 is the faster file, not Q4_K_M.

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
  other processes used while it ran: 0.1 to 0.2 of a core and no GPU time to speak of, except in
  four of the 64 rows (0.4 to 0.9 of a core). In three of those the screen was in use, for up to
  3.7 s of GPU time. All four are CPU rows, each is one round of three, and no Metal row was hit.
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

## The engine project's published figures, on this chip

The project's own profile (its `jfk` 11.0 s and `dots` 35.3 s clips, one warm-up, mean of three),
beside what its model pages at v0.6.0 publish for an M4 Max. Milliseconds.

| | Metal, `jfk`: M4 Max / here | Metal, `dots` | CPU, `jfk` | CPU, `dots` |
|---|---|---|---|---|
| v2 Q8_0 | 55 / **102** | 142 / **301** | 278 / 280 | 987 / 942 |
| v2 Q4_K_M | 56 / **108** | 145 / **310** | 318 / 389 | 1,090 / 1,284 |
| 110M Q8_0 | 27 / **46** | 69 / **127** | 70 / 79 | 252 / 271 |
| `whisper-small.en` Q8_0 | 119 / **221** | 384 / **683** | 597 / 715 | 1,390 / 1,811 |

ONNX Runtime with v2 int8 at 8 threads takes 179 and 584 ms on the same two clips here.
**An M1 Max takes 1.7 to 2.1 times as long as the published M4 Max on Metal, and 1.0 to 1.3 times
as long on the CPU.** The published figures are plausible for their chip, but the gain from
Metal is smaller here: 2.7 and 3.6 times the engine's own CPU time on `jfk` (Q8_0 and Q4_K_M),
where the M4 Max shows 5.1 and 5.7.

## Question 2: first runs on Metal

**No per-length cost.** Ten new lengths against the same ten again, in one process, medians:

| | new lengths | the same clips again | 8.1 s clip, ten times |
|---|---|---|---|
| v2 Q4_K_M | 0.129 | 0.127 | 0.094 |
| v2 Q8_0 | 0.123 | 0.124 | 0.089 |
| 110M Q8_0 | 0.055 | 0.054 | 0.041 |

**The first run after a load costs about 0.02 s extra**: a 1.4 s clip takes 0.066 s first and
0.047 s second for v2 Q4_K_M; 0.040 and 0.024 s for the 110M model.

**The first run ever costs about 5 s, inside `import transcribe_cpp`.** Importing the binding
initialises Metal, which compiles 37 shader libraries from source. The first import on this
machine logged 4.97 s for it. macOS keeps the result per application, so the cost was repeated on
purpose with Python inside a throwaway `.app` with a new bundle identifier:

| Python in a new `.app` | import | load | first clip | second | the next ten new lengths |
|---|---|---|---|---|---|
| v2 Q4_K_M, first process | **5.52** | 0.02 | **0.52** | 0.05 | three of them 0.06 to 0.24 slower than usual |
| v2 Q4_K_M, second process | 0.09 | 0.02 | 0.07 | 0.06 | normal |
| 110M Q8_0, first process | **4.95** | 0.01 | **0.45** | 0.09 | three of them 0.06 to 0.22 slower |
| 110M Q8_0, second process | 0.09 | 0.01 | 0.04 | 0.03 | normal |

- **It belongs to the app, not the model or the library file.** Replacing the app in place with a
  "2.0" carrying freshly copied libraries did not recompile (import 0.14 s). A new path to the
  Python executable did (5.2 to 5.7 s), even with library files already seen. An engine upgrade
  that changes the shaders should pay again; that, and a macOS update, were not tested.
- **It happens at import, before any model is named**, so a warm-up transcription does not hide
  it. The import has to be in the worker, and off the path of anything the user waits for.
- **Cadent's cleanup already pays a cost like it on macOS.** The first `Cleaner.load` with
  this build of `llama-cpp-python` took 7 s longer than the next. Part of
  that is reading a 2.5 GB file for the first time.

**A GPU that has been idle is slower for one clip**, which is how a dictation usually finds it:

| 8.1 s clip | back to back | after 8 s idle |
|---|---|---|
| engine Metal, v2 Q4_K_M | 0.094 | 0.122 to 0.137 |
| engine Metal, v2 Q8_0 | 0.089 | 0.120 to 0.130 |
| engine Metal, 110M Q8_0 | 0.041 | 0.054 to 0.077 |
| ONNX Runtime CPU, v2 int8 | 0.183 to 0.188 | 0.195 to 0.214 |
| engine CPU, 110M Q8_0 | 0.062 to 0.064 | 0.085 to 0.122 |

So for a dictation after a pause v2 on Metal is about 1.6 times faster than ONNX Runtime at this
length, not 2. (One further process of the last row, during a burst of other activity, read 0.090
back to back and about 0.14 after idle.)

## Question 11: load plus a first short run

`Model(...)`, a session and one 1.4 s clip in a new process, default threads, library import shown
apart. Median of five. "Cold" drops the model file from the page cache first (`msync` with
`MS_INVALIDATE`; `mincore` confirmed 0% cached before every cold run). The shader cache was warm.
The disk reads the evicted file at 6.8 GB/s.

| | import | cold: load + run | warm: load + run |
|---|---|---|---|
| engine **Metal**, v2 Q4_K_M | 0.09 | 0.08 + 0.07 = **0.15** | 0.02 + 0.06 = 0.08 |
| engine **Metal**, v2 Q8_0 | 0.09 | 0.12 + 0.06 = **0.19** | 0.02 + 0.06 = 0.08 |
| engine **Metal**, 110M Q8_0 | 0.09 | 0.03 + 0.04 = **0.07** | 0.01 + 0.04 = 0.05 |
| engine CPU, v2 Q4_K_M | 0.09 | 0.13 + 0.07 = 0.21 | 0.07 + 0.07 = 0.14 |
| engine CPU, v2 Q8_0 | 0.09 | 0.17 + 0.06 = 0.24 | 0.07 + 0.06 = 0.12 |
| engine CPU, 110M Q8_0 | 0.09 | 0.04 + 0.02 = 0.06 | 0.02 + 0.02 = 0.04 |
| ONNX Runtime CPU, v2 int8 (one session; Cadent builds two) | 0.04 | 0.49 + 0.08 = 0.56 | 0.46 + 0.08 = 0.54 |
| faster-whisper CPU, `distil-small.en` | 0.10 | 0.27 + 0.57 = 0.84 | 0.26 + 0.56 = 0.82 |

**An idle worker can drop its model**, though on Metal it hardly needs to (see Memory). Reloading
v2 from a cold file and running a clip takes 0.15 s on Metal, and a worker that has exited
altogether is back in 0.24 s plus Python's start. The spread over five runs was under 0.03 s in
every row.

## Memory

MiB. **Footprint** is macOS's physical footprint (`proc_pid_rusage`; the same number `footprint`
and `vmmap --summary` print, and what Activity Monitor calls "Memory"): the process's own memory,
which cannot be dropped. **Mapped file** is the model file resident in the process, from `vmmap
--summary`; the OS can reclaim it. **Resident** is `psutil`'s `rss`. Python, numpy and the clips
are 40 of each.

| | footprint after load | after a 2.6 s and four 21.9 s clips | after question 1 (clips to 49.8 s) | resident, then | mapped file, then | GPU memory, system-wide |
|---|---|---|---|---|---|---|
| ONNX Runtime CPU, v2 int8 | 972 | **1,401** | **2,497** | 2,523 | 0 | 0 |
| faster-whisper CPU, `distil-small.en` | 632 | **759** | **813** | 880 | 1 | 0 |
| engine **Metal**, v2 Q4_K_M | 135 | **161** | **187** | 250 | 40 | +615 |
| engine **Metal**, v2 Q8_0 | 133 | **159** | **187** | 250 | 41 | +650 to 828 |
| engine **Metal**, 110M Q8_0 | 106 | **126** | **156** | 215 | 37 | +289 |
| engine Metal, `whisper-small.en` Q8_0 | 80 | 170 | 187 | 240 | 30 | +687 |
| engine CPU, v2 Q4_K_M | 425 | 456 | 485 | 991 | 483 | 0 |
| engine CPU, v2 Q8_0 | 425 | 457 | 487 | 1,234 | 726 | 0 |
| engine CPU, 110M Q8_0 | 157 | 187 | 215 | 397 | 159 | 0 |
| engine CPU, `whisper-small.en` Q8_0 | 91 | not run | 197 | 504 | 284 | 0 |

- **What Metal adds does not show in the process.** "GPU memory" is the rise in the graphics
  driver's "In use system memory" (`ioreg`), and the system's wired pages (`vm_stat`) rose by the
  same amount or up to about 160 more. Of that, `footprint` charges the process with about 11 MiB.
  It is the model file, wired so the GPU can read it, plus about 155 MiB of working buffers. **So
  a Metal worker with v2 Q4_K_M really holds about 0.8 GiB while in use, though Activity Monitor
  will show about 160 MiB.**
- **While Metal is in use the weights are not reclaimable.** On the CPU they are page cache the OS
  can take back; wired pages are not. **ggml then lets go of them by itself**: its Metal log sets
  a 180 s keep-alive, and in a process left idle the wired memory and the driver's figure were
  back at the level from before the load at the 270 s sample (still up at 240 s). The process
  stayed at 116 MiB and its next clip took 0.070 s, no slower than the first run after a load.
- **Closing the model gives the memory back**, though in some runs 160 to 360 MiB of GPU memory
  was still counted a second later (none for the 110M model, or after the long idle run).
- **ONNX Runtime grows with the longest clip it has seen**: 972 MiB after load, 1,401 after a 22 s
  dictation, 2,497 after a 50 s one, and it keeps that. The engine grows by about 50.
- `uss` misleads here: for the CPU rows it counts the mapped file as private (966 for v2 Q4_K_M).

## Question 3: the engine and the cleanup LLM on Metal, in one process

**They share a process.** The engine with v2 Q4_K_M on Metal, and Qwen3-4B Q4_K_M loaded by
`cadent.cleanup.Cleaner` on `auto`, which landed on `gpu`. `a` is the engine, `l` the LLM.

| Order | Engine: 11.0 s, then 8.1 s clip | Cleanup of a 20-word sentence | Output |
|---|---|---|---|
| `al` | 0.120, 0.094 | 0.40, then 0.31 | correct |
| `la` | 0.116, 0.094 | 0.37, then 0.31 | correct |
| `alal` | 0.121, 0.094; again 0.113, 0.109 | 0.37, then 0.31; again 0.31 | correct |
| `lala` | 0.114, 0.094; again 0.109, 0.094 | 0.37, then 0.31; again 0.31 | correct |

Neither slowed the other, taking turns. Both at once
was run on 2026-12-29: see the `wavo` section. Two full sets of ggml
libraries were loaded, each from its own package; the file names differ (`libggml.dylib` against
`libggml.1.dylib`), as on Linux. Both together had a footprint of about 820 MiB.

**A process that exits with a Metal model still open aborts**, in either library alone:

```
ggml-metal-device.m:1042: GGML_ASSERT([rsets->data count] == 0) failed        (exit 134, SIGABRT)
```

Sharing a process does not cause it. The engine alone and the LLM alone both did it (a plain
Python script escapes it, because the binding closes the engine's model at shutdown), and closing
the models first exits cleanly in every combination. A worker must close its model before it exits
normally. `Cleaner.unload` only drops its reference, and nothing here checked whether Cadent
quitting with cleanup loaded runs into this on macOS today. It is worth a look.

## Cadent's own footprint

**Not measured: Cadent is not installed on this Mac and was not running.** Rows 1 and 3 of the
language note's §9 stay open for macOS.

## What this changes

| Claim | Here |
|---|---|
| Engine note, verdict and §9: "GPU speech on macOS" rests on the project's figures | **Confirmed, and measured**: v2 on Metal is 2.2 times faster than today's Parakeet and 6.7 times faster than today's default. At 8 to 10 s of speech that is 0.10 s against 0.19 to 0.22 and 0.68 to 0.78. After a pause the lead over Parakeet is about 1.6 times |
| §4: Metal is "plausibly a 3 to 5 times gain on Apple silicon" | **Weaker on this chip**: 2.7 to 3.7 times the engine's own CPU, 2.2 times today's ONNX Runtime, 1.6 times ONNX Runtime at 8 threads |
| §4, published: v2 takes 0.055 s for 11 s on an M4 Max's Metal, 0.28 s on its CPU | **Metal is half that speed here** (0.102 s); the CPU matches (0.280 s) |
| §4: Parakeet v2 is 1.3 to 3.4 times slower on the engine's CPU path at equal threads | **Confirmed**: 1.7 to 2.7 times. At default threads it is still slower here, 1.2 to 1.7, unlike on beast |
| §4, §7: Q4_K_M is the faster file on a CPU | **Contradicted on Apple silicon**: Q8_0 is 1.4 times faster on the CPU, as the project's M4 Max figures also show. On Metal they are level, so Q4_K_M still fits as the default there, being smaller |
| §4: the 110M model beats ONNX Runtime's v2 on a CPU | **Confirmed**: 1.9 times at 4 threads, 2.2 at 8, 2.9 at defaults |
| §4: `whisper-small.en` is level with `distil-small.en` | **Confirmed**: 0.86 against 0.87 s at default threads |
| §4: a third of ONNX Runtime's private memory | **Confirmed on the CPU**: 456 against 1,401 MiB. **On Metal it depends on the count**: 161 MiB in the process, and about 0.6 GiB more wired for the GPU |
| §4: most of a loaded model is memory the OS can reclaim | **True on the CPU. On Metal only once idle**: the weights are wired in use, and released after about four minutes |
| §3, question 2: no first-length cost on a GPU | **Confirmed for Metal** |
| §3, §7: a warm-up on Vulkan hides the one-off shader build | **Metal has the same cost, 5 s, in a different place**: at library import, once per app |
| §7, question 11; language note §9, row 7: an idle model can be unloaded | **Yes on Metal, and barely needed**: 0.15 s to reload v2 and run from a cold file, and an idle loaded model shrinks to 116 MiB by itself |
| §7, question 9: the ladder is as accurate as today's rows | **Confirmed on Metal**: 2.78, 3.04 and 4.35%, against 2.96 and 6.52% for today's two here |
| §6, question 3: the engine and llama.cpp on Metal in one process | **They work together.** A worker is not required on macOS for that reason |
| Language note §8: private memory falls from about 940 to about 400 MiB | **Larger here**: 1,401 to 161 MiB of footprint for a bare process, with the GPU memory above on top |
| `macos-bench-m1max.md`: Parakeet v2 0.30 s, `distil-small.en` 0.78 s | **Consistent**: 0.29 and 0.87 s, on longer clips and newer files |

**For the decision:** the speed case for macOS is real but modest against Parakeet, because
today's Parakeet is already under 0.3 s here. The larger gains are against the default model,
in the CPU left free, in reload time and in ONNX Runtime's memory growth. Where Metal is not
used, v2 gets slower than today, and Q8_0 is the file to pick.

**Not done:** Cadent's own footprint and launch time (not installed); the pre-December ONNX export;
the engine and the LLM generating at the same moment; the shader cost after a macOS or engine
update; the battery, and Low Power Mode; any Apple chip but this one.

## `wavo` on this Mac (2026-12-29)

[`wavo`](https://github.com/vladkens/wavo) 0.11.1 is the pure-Rust engine benched on beast in
[`pure-rust-speech-engines.md`](pure-rust-speech-engines.md) ("the survey"). It ran here on the
same Parakeet v2 Q8_0 file as `transcribe.cpp` ("the engine"), on all three of its macOS
backends: Metal, the Neural Engine and the CPU. **Every baseline in this section was run again in
the same session, interleaved with `wavo`**; none is copied from the sections above.

- **On Metal it is not usefully faster.** Back to back its median over the ten clips is 0.118 s
  against the engine's 0.124 s. **After a pause it is slower**: 0.14 s against 0.12 s for an 8 s
  clip.
- **The Neural Engine is the fastest backend when kept busy and the slowest of the three
  accelerated ones after a pause.** Its median is 0.092 s, and an 8 s clip takes 0.062 s back to
  back, but 0.18 s after 8 idle seconds.
- **On the CPU it is 1.1 to 1.2 times faster than the engine**, not beast's 2.4 to 3.4, and ONNX
  Runtime beats both.
- **Accuracy is the same**: 32 errors on Metal and the CPU, 31 on the Neural Engine, 32 for the
  engine.
- **Memory depends on the backend.** On Metal `wavo` keeps about 765 MiB of its own while idle,
  where the engine falls to about 120. On the Neural Engine it holds 47 MiB, the least of
  anything measured here.

### Rig, and what differs from the survey

- The Mac, OS build, clips, accuracy set and Python packages are those of the Rig section, on
  mains power with Low Power Mode off. rustc 1.101.0, installed inside the scratch directory.
- `wavo` was called through the survey's shim, built as a `dylib`, with a third backend added for
  the Neural Engine. Its thread count comes from the survey's one-line patch; default rows use
  the crate's own count, which is all 10 cores.
- **69 rows (23 configurations, three rounds, random order), one process at a time.** Other
  processes used 0.1 to 0.2 of a core throughout, 0.4 in one row, and no GPU time to speak of.
  Medians of the three rounds agreed within 3%.

### Latency over Cadent's ten clips

As in question 1: each clip once, in a process warmed by one other clip. "Min" is the shortest
clip's time, near enough; "best" is the median of each clip's fastest run.

| Runtime, model | min | median | p95 | best | cores |
|---|---|---|---|---|---|
| **`wavo` Metal**, v2 Q8_0 | 0.047 | **0.118** | 0.325 | 0.116 | 0.6 |
| **`wavo` Neural Engine**, v2 Q8_0 | 0.048 | **0.092** | 0.262 | 0.092 | 0.8 |
| engine Metal, v2 Q8_0 | 0.043 | **0.124** | 0.378 | 0.123 | 1.8 |
| engine Metal, v2 Q4_K_M | 0.043 | **0.129** | 0.391 | 0.128 | 1.7 |
| engine Metal, 110M Q8_0 | 0.024 | **0.055** | 0.163 | 0.053 | 1.6 |

| CPU: min / **median** / p95 | 4 threads | 8 threads | default |
|---|---|---|---|
| **`wavo`**, v2 Q8_0 | 0.063 / **0.513** / 1.663 | 0.052 / **0.299** / 0.918 | 0.057 / **0.308** / 0.912 |
| engine, v2 Q8_0 | 0.044 / **0.624** / 2.063 | 0.031 / **0.351** / 1.176 | 0.030 / **0.343** / 1.177 |
| engine, v2 Q4_K_M | 0.055 / **0.859** / 2.792 | 0.035 / **0.474** / 1.592 | 0.036 / **0.472** / 1.578 |
| engine, 110M Q8_0 | 0.013 / **0.167** / 0.588 | 0.011 / **0.096** / 0.341 | 0.011 / **0.098** / 0.342 |
| ONNX Runtime, v2 int8 | 0.040 / **0.319** / 1.170 | 0.034 / **0.210** / 0.723 | 0.038 / **0.287** / 1.037 |

By clip length, first pass, median of three rounds:

| | 0.7 s | 1.4 | 2.8 | 8.1 | 10.2 | 15.9 | 21.9 | 29.7 | 35.0 | 49.8 |
|---|---|---|---|---|---|---|---|---|---|---|
| `wavo` Metal | 0.047 | 0.049 | 0.059 | 0.089 | 0.093 | 0.143 | 0.180 | 0.231 | 0.275 | 0.366 |
| `wavo` Neural Engine | 0.056 | 0.048 | 0.051 | 0.062 | 0.066 | 0.117 | 0.134 | 0.192 | 0.202 | 0.312 |
| engine Metal, v2 Q8_0 | 0.043 | 0.045 | 0.054 | 0.089 | 0.099 | 0.149 | 0.191 | 0.256 | 0.303 | 0.440 |
| `wavo` CPU, 8 threads | 0.052 | 0.065 | 0.095 | 0.201 | 0.246 | 0.353 | 0.472 | 0.633 | 0.741 | 1.063 |
| engine CPU, v2 Q8_0, 8 threads | 0.031 | 0.046 | 0.078 | 0.217 | 0.268 | 0.431 | 0.607 | 0.806 | 0.941 | 1.368 |

- **On Metal the two are level up to about 16 s.** `wavo` pulls ahead with length, to 1.2 times at
  50 s.
- **The Neural Engine runs a fixed 15 s window**, so every clip up to 10 s costs about 0.05 to
  0.07 s, and longer ones are cut at pauses and joined.
- **On the CPU `wavo` is 1.22 times faster than the engine at 4 threads, 1.17 at 8 and 1.11 at
  defaults**, and slower on clips under 3 s. ONNX Runtime is faster than `wavo` by 1.6, 1.4 and
  1.1 times.

**After a pause the order changes.** The same 8.1 s clip, medians over two processes; the 8 s
column has six samples and the others two:

| | back to back | after 2 s idle | after 8 s | after 40 s |
|---|---|---|---|---|
| engine Metal, v2 Q8_0 | 0.089 | 0.123 | **0.122** | 0.121 |
| engine Metal, v2 Q4_K_M | 0.095 | 0.125 | **0.127** | 0.124 |
| engine Metal, 110M Q8_0 | 0.040 | 0.068 | **0.072** | 0.073 |
| `wavo` Metal, v2 Q8_0 | 0.087 | 0.140 | **0.139** | 0.144 |
| `wavo` Neural Engine, v2 Q8_0 | 0.062 | 0.158 | **0.183** | 0.197 |
| `wavo` CPU, v2 Q8_0, default threads | 0.210 | 0.232 | **0.228** | 0.231 |
| ONNX Runtime CPU, v2 int8, default threads | 0.183 | 0.209 | **0.206** | 0.209 |

A dictation nearly always follows a pause, so this is the table to choose by. In it the engine on
Metal is 1.1 times faster than `wavo` on Metal and 1.5 times faster than the Neural Engine. An
earlier process of each, with four 8 s gaps, agrees: 0.13 to 0.17 s for `wavo` Metal, 0.17 to 0.20
for the Neural Engine, 0.12 to 0.13 for the engine. Why each backend slows is not traced; both of
`wavo`'s release their wired memory between uses (see Memory).

### Against the engine project's clips

Mean of three runs after one, in ms, as in the published-figures section:

| | `jfk`, 11.0 s | `dots`, 35.3 s |
|---|---|---|
| `wavo` Metal / engine Metal, v2 Q8_0 | 104 / 102 | 265 / 298 |
| `wavo` Neural Engine, v2 Q8_0 | 55 | 199 |
| `wavo` CPU / engine CPU, v2 Q8_0, default threads | 252 / 278 | 739 / 941 |
| `wavo` Metal / engine Metal, `whisper-small.en` Q8_0 | 191 / 223 | 611 / 682 |

`wavo`'s documentation gives 52 to 70 ms for 11 s on an M1's Neural Engine, which this matches.

### Which CPU path it takes

- **NEON with the dot product.** The M1 Max has `FEAT_DotProd` and no `FEAT_I8MM` (`sysctl
  hw.optional.arm`). On an Apple chip `wavo` rounds its input to 16 bits, not 8, and runs its
  `tile_i16` kernel on `sdot` (`src/cpu/gemm.rs`: `i8_rows()` is false for Apple). It would not
  use i8mm on a newer Mac either.
- **`WAVO_KERNELS=portable` turns that off**, leaving 32-bit float NEON. Median over the ten clips:

| | 4 threads | 8 threads |
|---|---|---|
| `wavo`, as shipped | 0.513 | 0.299 |
| `wavo`, `sdot` off | 0.747 | 0.425 |
| engine, v2 Q8_0 | 0.624 | 0.351 |

- **So the whole CPU lead is the `sdot` kernel**, worth 1.4 to 1.5 times; without it `wavo` is 1.2
  times slower than the engine. The engine's CPU library contains `sdot` code too, so here both
  sides use the instruction. That fits q's finding that beast's lead leans on VNNI.
- The same switch on Metal drops `wavo` to its portable shaders: 0.287 s against 0.118.

### Accuracy

| Parakeet v2 Q8_0 unless marked | errors of 1,150 | WER | same transcript as the engine on Metal |
|---|---|---|---|
| `wavo` Metal | 32 | 2.78% | 72 of 73 |
| `wavo` CPU | 32 | 2.78% | 72 |
| `wavo` Neural Engine | 31 | 2.70% | 69 |
| `wavo` Metal and CPU, portable kernels | 32 each | 2.78% | 72 each |
| engine Metal / engine CPU | 32 / 32 | 2.78% | – / 72 |
| engine Metal / CPU, v2 Q4_K_M | 35 / 34 | 3.04% / 2.96% | |
| engine Metal / CPU, 110M Q8_0 | 50 / 51 | 4.35% / 4.43% | |
| ONNX Runtime CPU, v2 int8 | 34 | 2.96% | |
| `wavo` Metal, `whisper-small.en` Q8_0 | 70 | 6.09% | |

`wavo` gives the same text on Metal, on the CPU and with its portable kernels, letter for letter,
on all 73. Only three of the 73 are longer than the Neural Engine's window, so the five of Cadent's
clips over 15 s were also scored against the script they were spoken from: 3 errors on the Neural
Engine, 6 on `wavo` Metal, 5 on engine Metal. The words hold up. The punctuation at the cuts does
not always: one sentence came back as "deprecation warnings before removals. and a settings page".

### First run, load and memory

**First run.** Python inside a throwaway `.app` with a new bundle identifier, as before:

| | first process | second process | after replacing the app in place |
|---|---|---|---|
| `wavo` Metal: load + first clip | **0.92 to 0.97** + 0.08 (1.15 the first time on this Mac) | 0.07 + 0.08 | 0.08 + 0.08 |
| engine Metal: import + load + first clip | **5.28** + 0.03 + 0.49 | 0.09 + 0.02 + 0.06 | 0.14 + 0.02 + 0.07 (28 December) |
| `wavo` Neural Engine: prepare and load + first clip | **18.8 to 19.0** + 0.08 | 0.09 + 0.08 | 0.17 + 0.09 |

- **`wavo`'s Metal shaders cost under a second, once per app**, against more than 5 s for the
  engine, and its first clips are not slowed afterwards.
- **The Neural Engine needs a preparation step of about 19 s per app**: 1.4 s to write and compile
  a Core ML program, the rest for macOS to compile it for the hardware. The first on this machine
  took 20.3 s. Without it a load on that backend fails, and `Backend::Auto` uses Metal.
- **It also costs disk**: 649 MiB in `~/Library/Caches/wavo`, and `du` shows as much again in the
  app's own Core ML cache, on top of the 696 MiB model.

**Load plus a first 1.4 s clip**, new process, median of five:

| | cold file | warm |
|---|---|---|
| `wavo` Metal | 0.20 + 0.07 = **0.27** | 0.06 + 0.07 = 0.14 |
| `wavo` Neural Engine | 0.09 + 0.09 = **0.17** | 0.08 + 0.09 = 0.17 |
| `wavo` CPU | 0.16 + 0.07 = **0.23** | 0.05 + 0.07 = 0.12 |
| engine Metal, v2 Q8_0 | 0.13 + 0.06 = **0.19** | 0.02 + 0.06 = 0.08 |
| engine Metal, v2 Q4_K_M | 0.08 + 0.06 = **0.15** | 0.02 + 0.07 = 0.08 |
| engine Metal, 110M Q8_0 | 0.03 + 0.04 = **0.07** | 0.01 + 0.04 = 0.05 |
| engine CPU, v2 Q8_0 | 0.17 + 0.06 = **0.24** | 0.07 + 0.06 = 0.12 |
| ONNX Runtime CPU, v2 int8 | 0.49 + 0.08 = **0.57** | 0.47 + 0.08 = 0.54 |

The engine's rows leave out 0.09 s of library import. "Cold" evicts the model file, and the
prepared program in `~/Library/Caches/wavo`; the copy in macOS's own Core ML cache was not
evicted, so the Neural Engine's cold figure is a floor.

**Memory**, MiB. "Working total" adds what the system wires for the GPU or Neural Engine to the
part of the footprint that is not already the same memory.

| | footprint after load | after four 21.9 s clips | after the ten clips | wired by the system while working | working total | idle: footprint, wired |
|---|---|---|---|---|---|---|
| `wavo` Metal, v2 Q8_0 | 742 | **770** | 805 | +873, of which 696 is in the footprint | about 950 | **764**, 0 |
| `wavo` Neural Engine, v2 Q8_0 | 46 | **47** | 64 | +708 | about 755 | **47**, 0 |
| engine Metal, v2 Q8_0 | 135 | **160** | 190 | +956 | about 1,100 | not run |
| engine Metal, v2 Q4_K_M | 134 | **158** | 184 | +679 | about 830 | **116**, 0 (28 December) |
| engine Metal, 110M Q8_0 | 105 | **125** | 157 | +340 | about 455 | not run |
| `wavo` CPU, v2 Q8_0 | 795 | **830** | 922 | 0 | 830 | not run |
| engine CPU, v2 Q8_0 | 426 | **453** | 488 | 0 | 453, and 726 of mapped file | not run |
| ONNX Runtime CPU, v2 int8 | 972 | **1,406** | 2,504 | 0 | 1,406 | not run |

- **`wavo` copies the weights; the engine maps them.** On Metal that copy is 696 MiB of the
  process's own memory, and it stays for as long as the model is loaded. It was still there after
  five idle minutes. The OS can compress or swap it but not drop it.
- **Wired memory goes back sooner than the engine's**: by the first sample, 30 s after the last
  clip, on Metal and on the Neural Engine, where the engine takes about four minutes. The first
  2.6 s clip after five idle minutes took 0.084 s on Metal and 0.138 s on the Neural Engine.
- **On the Neural Engine the model never enters the process.** Loaded and idle it is the lightest
  thing measured here, at 47 MiB.
- **Closing the model** returned all but about 55 MiB on Metal and 46 on the Neural Engine. On the
  CPU 491 MiB was still counted a second later.

### One process with the cleanup model

`wavo` on Metal, `wavo` on the Neural Engine and the engine on Metal, each with Qwen3-4B Q4_K_M
loaded by `cadent.cleanup.Cleaner` on the GPU through `llama-cpp-python` 0.3.38. Both orders
worked for all three. Then both ran at once from two threads for 15 s, on the 11.0 s clip and a
20-word cleanup (medians, seconds, alone → together):

| | speech | cleanup | outputs matching the single-threaded ones |
|---|---|---|---|
| `wavo` Metal | 0.10 → 0.16 to 0.18 | 0.30 to 0.32 → 0.56 to 0.64 | all of 265 and 77 |
| `wavo` Neural Engine | 0.06 → **0.07** | 0.34 → **0.39** | all of 422 and 78 |
| engine Metal | 0.10 → 0.18 | 0.31 → 0.52 | all of 171 and 59 |

- **They share a process, and the Neural Engine keeps speech off the GPU**: speech and cleanup
  barely slow each other there, where on Metal each takes 1.6 to 2.1 times as long.
- **It also shares one Rust program with `llama-cpp-2` 0.1.161 on Metal**, built from the survey's
  source with the same 4B model: speech first and cleanup first both worked, then 50 rounds of
  each at once, every output matching. It exits with code 0, since Rust closes both models.
- **`wavo` has no exit-time abort.** With the model deliberately never closed, a process exits with
  code 0 on all three backends; the engine on Metal exits 134 in the same test. (A plain Python
  script escapes it, because the binding closes the model at shutdown.) With `llama-cpp-python`
  loaded the process still aborts unless the LLM is closed first, and the backtrace is in llama.cpp's
  own library.

### Binary size and build time

A program that loads a model and transcribes a WAV file, release build, thin LTO, one codegen unit,
stripped, over the same program without an engine (333 KiB). Built from an empty `target` with
the crates already downloaded, once each.

| | added to the binary | clean build | includes |
|---|---|---|---|
| **`wavo`** | **4.7 MiB** | 38 s | Metal, Neural Engine and CPU |
| `transcribe-cpp` 0.6.0 crate, `metal` feature | 8.7 MiB | 26 s | Metal and CPU; needs CMake and a C++ compiler |
| `transcribe-cpp` 0.6.0 crate, default features off | 3.0 MiB | 26 s | CPU only; the same tools |

`cargo tree` lists 87 lines for `wavo` here, with no `cc`, CMake, bindgen or `ring` among them. It
calls Apple's Metal and Core ML frameworks. All three link only libraries that ship with macOS.

### What failed or could not be measured

- **`wavo` refuses the two files the notes propose as defaults**, on every backend: Q4_K_M ("tensor
  enc.pre_encode.out.weight is Q4_K: wavo reads F32, F16 and Q8_0") and the 110M Parakeet
  ("stt.frontend.num_mels is 80, only [128] supported").
- **The Neural Engine without preparation** fails at load: "the model is not prepared for the
  Neural Engine".
- Nothing gave wrong text, and no backend failed to load once prepared.
- Not measured: power (it needs `sudo`), the Neural Engine's first load after macOS drops its own
  cache or is updated, an idle hold for the rows marked "not run", and any other Apple chip.
  `wavo`'s command-line tool asks macOS for a higher scheduling class than the library does; only
  the library was run.

### What this changes

| Claim | Here |
|---|---|
| Survey: `wavo` is 2.4 to 3.4 times faster than the engine on a CPU | **Not on Apple silicon**: 1.1 to 1.2 times, and slower on clips under 3 s |
| Survey: 1.6 times faster on a GPU | **Not on Metal**: 1.05 times back to back, and 1.1 times slower after a pause |
| Survey: faster than ONNX Runtime in every cell | **Contradicted**: ONNX Runtime is 1.1 to 1.6 times faster on this CPU |
| q: the CPU lead leans on VNNI | **Consistent**: here it is all in the `sdot` kernel, which the engine's build has as well |
| Survey: the same accuracy | **Confirmed** on Metal, the CPU and the Neural Engine |
| Survey: about twice the engine's private memory | **Confirmed on the CPU** (830 against 453 MiB), **worse on Metal** (770 against 160, and 764 against about 116 when idle), **reversed on the Neural Engine** (47) |
| Survey: shares a process with llama.cpp | **Confirmed on Metal and the Neural Engine**, both running at once. The engine manages it on macOS too |
| This note, question 2: the first Metal run costs 5 s | **An engine cost, not a Metal one**: `wavo` pays under 1 s |

**For the decision:** on this Mac nothing in speed argues for `wavo` over the engine on Metal, and
memory argues against it. The Neural Engine is the interesting part: the smallest footprint, and
speech that does not compete with cleanup for the GPU. It is paid for with 19 s of preparation, up
to 1.3 GiB of disk and the slowest accelerated answer after a pause, 0.18 s, which is still well
under Cadent's one-second bar.

## Commands

All in a scratch directory outside the repository, since deleted with the models. Timed processes
ran one at a time; only the accuracy runs shared the machine, since load does not change WER.

```sh
caffeinate -ims &
uv venv --python 3.12 venv
uv pip install --python venv/bin/python transcribe-cpp numpy huggingface_hub psutil \
    "onnx-asr>=0.13" onnxruntime faster-whisper av==18.0.0 pyarrow platformdirs rapidfuzz jellyfish
uv venv --python 3.12 venv-lock     # numpy psutil onnx-asr==0.13.0 onnxruntime==1.28.0
                                    # ctranslate2==4.8.1 faster-whisper==1.2.1 av==18.0.0
uv venv --python 3.12 venv-llama    # transcribe-cpp numpy psutil platformdirs rapidfuzz jellyfish
                                    # llama-cpp-python==0.3.38 (45 s from source, Metal on by default)

python scripts/fetch.py
python <repository>/scripts/bench_cpu_stt.py --make-set audio
for r in 1 2 3; do python scripts/rows.py $r; done      # question 1, and memory after the runs
python scripts/first.py v2-q8                           # the first model run on this machine
python scripts/newapp.py metal v2-q4                    # question 2, a first run repeated; 110m-q8
python scripts/update.py metal
python scripts/lengths.py metal v2-q4 8                 # v2-q8, 110m-q8
python scripts/idle.py
python scripts/published.py                             # jfk.wav and dots.wav from the engine's samples/
python scripts/loads.py metal:v2-q4 cpu:v2-q4 ort:v2-int8 fw:distil-small.en   # question 11
python scripts/sysmem.py metal v2-q4 330                # memory; 0 for no idle spell
python scripts/wer_prep.py <repository>
python scripts/wer.py <repository> metal v2-q4
python scripts/coexist.py <repository> al [close]       # la, alal, lala, a, l
ioreg -r -c AGXDeviceUserClient -l -w 0                 # GPU time per process, without sudo
```

Model revisions are in `fetch.py`, the ones the beast note names; all four engine repositories'
files were still current. The cleanup model was the copy already on this Mac from Cadent's own
download. Rounds 2 and 3 of `rows.py` leave out `whisper-small.en` on the CPU and faster-whisper at
4 threads. Medians over rounds were taken from the JSON lines `row.py` writes.

The scripts below are as they stood on 2026-12-29. Since the first session they take a backend as
an argument, know about `wavo` and print a little more; what they time has not changed.

**For the `wavo` section**, in the same scratch directory after the set-up above. `$REPO` is this
repository. `parts/shim.rs` and `parts/coexist.rs` come from the survey's Files section; no
`sudo`, Homebrew or Xcode is needed, only Apple's command line tools.

```sh
export RUSTUP_HOME=$PWD/rust/rustup CARGO_HOME=$PWD/rust/cargo
export PATH=$PWD/rust/cargo/bin:$PWD/venv/bin:$PATH
mkdir -p dl crates parts bench-rs logs
curl -fL -o dl/rustup-init https://static.rust-lang.org/rustup/dist/aarch64-apple-darwin/rustup-init
chmod +x dl/rustup-init
dl/rustup-init -y --no-modify-path --profile minimal --default-toolchain 1.101.0
uv pip install --python venv/bin/python cmake ninja        # for the transcribe-cpp and llama-cpp-2 crates

curl -fL https://static.crates.io/crates/wavo/wavo-0.11.1.crate | tar xz -C crates
cp -R crates/wavo-0.11.1 crates/wavo-threads               # plus the survey's thread-count line:
perl -0pi -e 's/(let n = std::thread::available_parallelism\(\)\.map_or\(1, \|n\| n\.get\(\)\);\n)/$1    let n = std::env::var("WAVO_BENCH_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(n);\n/' \
    crates/wavo-threads/src/cpu/mod.rs
python3 - "$REPO/docs/research/pure-rust-speech-engines.md" <<'PY'
import re, sys
s = open(sys.argv[1]).read()
for n in ("shim.rs", "coexist.rs"):
    x = re.search(r"\*\*`parts/" + n + r"`\*\*\n\n```rust\n(.*?)```", s, re.S)[1]
    open("parts/" + n, "w").write(x.replace(", 100)", ", 20)"))   # shorter replies, for a 4B model
PY
sh scripts/mkcrates.sh                                     # writes bench-rs/, with parts/wavo.rs below
(cd bench-rs/wavo-c && cargo build --release)

python scripts/wavo_first.py gpu v2-q8                     # then prepare, ane, auto, cpu; v2-q4 and 110m-q8 fail
for r in 1 2 3; do python scripts/rows2.py $r; done        # latency, 5 to 6 minutes a round
for r in 1 2; do python scripts/idle3.py $r; done          # after a pause
python scripts/wer.py $REPO wavo-gpu v2-q8                 # wavo-ane, wavo-cpu
WAVO_KERNELS=portable TAG=-portable python scripts/wer.py $REPO wavo-cpu v2-q8
python scripts/newapp.py wavo-gpu v2-q8                    # wavo-prepare for the Neural Engine
python scripts/update.py wavo-gpu                          # wavo-prepare
python scripts/loads.py wavo-gpu:v2-q8 wavo-ane:v2-q8 wavo-cpu:v2-q8 metal:v2-q8
python scripts/sysmem.py wavo-gpu v2-q8 300 regions        # wavo-ane
python scripts/exitopen.py wavo-gpu v2-q8 leak; echo $?    # metal exits 134
venv-llama/bin/python scripts/coexist2.py $REPO wavo-gpu al    # wavo-ane, metal; la; add "close" to exit cleanly
for c in base wavo tcpp tcpp-metal; do (cd bench-rs/size-$c && cargo fetch && rm -rf target && time cargo build --release --offline); done
(cd bench-rs/coexist && LIBCLANG_PATH=/Library/Developer/CommandLineTools/usr/lib cargo build --release)
bench-rs/coexist/target/release/coexist ala audio/jfk.wav \
    models/parakeet-tdt-0.6b-v2-gguf/parakeet-tdt-0.6b-v2-Q8_0.gguf <Qwen3-4B GGUF> 99      # and lal
rm -rf ~/Library/Caches/wavo                               # what the Neural Engine preparation left
```

### Files

**`scripts/fetch.py`**

```python
import sys, os
from pathlib import Path
from huggingface_hub import snapshot_download, HfApi
M = Path(__file__).resolve().parent.parent/"models"
R = [("handy-computer/parakeet-tdt-0.6b-v2-gguf","58239cf6",["*Q8_0.gguf","*Q4_K_M.gguf"]),
 ("handy-computer/parakeet-tdt_ctc-110m-gguf","1c3f0d53",["*Q8_0.gguf"]),
 ("handy-computer/whisper-small.en-gguf","ab86448a",["*Q8_0.gguf"]),
 ("istupakov/parakeet-tdt-0.6b-v2-onnx","13288b36",["*.int8.onnx","nemo128.onnx","config.json","vocab.txt"]),
 ("Systran/faster-distil-whisper-small.en","ef77d905",["config.json","preprocessor_config.json","model.bin","tokenizer.json","vocabulary.*"])]
api = HfApi()
for repo, rev, pat in R:
    full = next(c.commit_id for c in api.list_repo_commits(repo) if c.commit_id.startswith(rev))
    head = api.repo_info(repo).sha
    p = snapshot_download(repo, revision=full, allow_patterns=pat, local_dir=M/repo.split("/")[1])
    print(repo, full[:8], "head", head[:8], [(f.name, f.stat().st_size) for f in sorted(Path(p).glob("*")) if f.is_file()], flush=True)
```

**`scripts/common.py`**

```python
import ctypes, json, os, re, statistics as st, subprocess, sys, time, wave
from pathlib import Path
import numpy as np, psutil
ROOT = Path(__file__).resolve().parent.parent
M = ROOT / "models"
GGUF = {"v2-q8": M/"parakeet-tdt-0.6b-v2-gguf/parakeet-tdt-0.6b-v2-Q8_0.gguf",
        "v2-q4": M/"parakeet-tdt-0.6b-v2-gguf/parakeet-tdt-0.6b-v2-Q4_K_M.gguf",
        "110m-q8": M/"parakeet-tdt_ctc-110m-gguf/parakeet-tdt_ctc-110m-Q8_0.gguf",
        "whisper-small.en-q8": M/"whisper-small.en-gguf/whisper-small.en-Q8_0.gguf"}
ONNX, FW = M/"parakeet-tdt-0.6b-v2-onnx", M/"faster-distil-whisper-small.en"
CLIPS = [f"{i:02d}" for i in range(1, 11)]

def wav(p):
    with wave.open(str(p), "rb") as w:
        assert w.getframerate() == 16000 and w.getnchannels() == 1
        return np.frombuffer(w.readframes(w.getnframes()), np.int16).astype(np.float32) / 32768
def clips(names): return {n: wav(ROOT/"audio"/f"{n}.wav") for n in names}
def ort_v2(threads=0):
    import onnx_asr, onnxruntime as ort
    kw = {}
    if threads:
        kw["sess_options"] = ort.SessionOptions(); kw["sess_options"].intra_op_num_threads = threads
    m = onnx_asr.load_model("nemo-parakeet-tdt-0.6b-v2", path=str(ONNX), quantization="int8",
                            providers=["CPUExecutionProvider"], **kw)
    return m, lambda a: m.recognize(a, sample_rate=16000).strip()
def engine(key, backend, threads=0):
    import transcribe_cpp as t
    t.set_log_callback(lambda level, msg: None)
    m = t.Model(str(GGUF[key]), backend=backend); s = m.session(n_threads=threads)
    return (m, s), lambda a: s.run(a, language="en").text.strip()
def fw(threads=0):
    from faster_whisper import WhisperModel
    m = WhisperModel(str(FW), device="cpu", compute_type="int8", cpu_threads=threads)
    def run(a):
        seg, _ = m.transcribe(a, language="en", vad_filter=True, beam_size=5)
        return " ".join(s.text.strip() for s in seg).strip()
    return m, run
def wavo(name, kind="gpu", threads=0):
    """wavo through the shim in parts/; kind: cpu, gpu, ane, auto, prepare (compile for the Neural Engine, then load)."""
    C = ctypes; d = C.CDLL(str(ROOT/"bench-rs/wavo-c/target/release/libwavo_c.dylib"))
    d.engine_load.restype = d.engine_run.restype = C.c_int64
    d.engine_load.argtypes = [C.c_char_p, C.c_char_p, C.c_size_t, C.POINTER(C.c_void_p), C.c_char_p, C.c_size_t]
    d.engine_run.argtypes = [C.c_void_p, C.c_void_p, C.c_size_t, C.c_char_p, C.c_char_p, C.c_size_t]
    d.engine_free.argtypes = [C.c_void_p]
    h, buf = C.c_void_p(), C.create_string_buffer(1 << 16)
    def text(n):
        s = buf.raw[:abs(n)].decode("utf-8", "replace")
        if n < 0: raise RuntimeError(s)
        return s
    info = text(d.engine_load(str(GGUF[name]).encode(), kind.encode(), threads, C.byref(h), buf, len(buf)))
    def run(a):
        a = np.ascontiguousarray(a, np.float32); return text(d.engine_run(h, a.ctypes.data, len(a), b"", buf, len(buf))).strip()
    return Wavo(info, lambda: d.engine_free(h)), run
class Wavo:
    def __init__(self, backend, close): self.backend, self.close = backend, close
    def __getitem__(self, i): return self if i == 0 else Closed
class Closed:
    close = staticmethod(lambda: None)
def make(kind, name, threads=0):
    if kind.startswith("wavo-"): return wavo(name, kind[5:], threads)
    if kind == "ort": return ort_v2(threads)
    if kind == "fw": return fw(threads)
    return engine(name, kind, threads)
def timed(f, a):
    t = time.perf_counter(); x = f(a); return time.perf_counter() - t, x

_libc = ctypes.CDLL("/usr/lib/libproc.dylib")
def footprint():
    b = (ctypes.c_uint64 * 64)()
    assert _libc.proc_pid_rusage(os.getpid(), 4, ctypes.byref(b)) == 0
    return b[2 + 7]
def mem():
    i = psutil.Process().memory_full_info()
    return {"rss": round(i.rss/2**20), "uss": round(i.uss/2**20), "foot": round(footprint()/2**20)}
def regions():
    o = subprocess.run(["footprint", str(os.getpid())], capture_output=True, text=True).stdout
    keep = [l.strip() for l in o.splitlines() if re.search(r"IOAccel|MALLOC|mapped file|TOTAL|Footprint|untagged|VM_ALLOC", l)]
    v = subprocess.run(["vmmap", "--summary", str(os.getpid())], capture_output=True, text=True).stdout
    keep += ["vmmap " + l.strip() for l in v.splitlines() if re.search(r"^(mapped file|IOAccel|Physical|TOTAL  )|^REGION TYPE", l)]
    return keep
def gpu():
    o = subprocess.run(["ioreg", "-r", "-d", "1", "-c", "IOAccelerator"], capture_output=True, text=True).stdout
    return int(re.search(r'"Device Utilization %"=(\d+)', o).group(1))
def background():
    c = psutil.cpu_percent(1.0); return {"cpu%": c, "gpu%": gpu(), "load1": round(os.getloadavg()[0], 1)}

def gpu_times():
    o = subprocess.run(["ioreg", "-r", "-c", "AGXDeviceUserClient", "-l", "-w", "0"], capture_output=True, text=True).stdout
    out = {}; pend = 0
    for l in o.splitlines():
        if '"AppUsage"' in l: pend = sum(int(x) for x in re.findall(r'"accumulatedGPUTime"=(\d+)', l))
        m = re.search(r'"IOUserClientCreator" = "pid (\d+), (.*)"', l)
        if m:
            k = (int(m[1]), m[2]); out[k] = out.get(k, 0) + pend; pend = 0
        if l.lstrip(" |").startswith("+-o"): pend = 0
    return out
class Others:
    """GPU and CPU time spent by every other process between start and stop."""
    def start(self):
        self.g = gpu_times(); c = psutil.cpu_times(); self.c = c.user + c.system + c.nice; self.s = time.process_time(); self.t = time.perf_counter(); return self
    def stop(self):
        w = time.perf_counter() - self.t; c = psutil.cpu_times(); s = time.process_time() - self.s
        d = {f"{n}": round((v - self.g.get((p, n), 0)) / 1e9, 3) for (p, n), v in gpu_times().items() if p != os.getpid()}
        return {"wall": round(w, 1), "other_cores": round((c.user + c.system + c.nice - self.c - s) / w, 2), "other_gpu_s": {k: v for k, v in d.items() if v > 0.005}}
```

**`scripts/row.py`**

```python
import sys
from common import *
kind, name, threads, reps = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
cl = clips(["00"] + CLIPS); warm = cl.pop("00")
time.sleep(2); bg, m0 = background(), mem()
t = time.perf_counter(); o, f = make(kind, name, threads); load = time.perf_counter() - t
m1 = mem()
first_run = timed(f, warm)[0]
oth = Others().start()
cpu0, w0 = time.process_time(), time.perf_counter()
T, X = {}, {}
for c, a in cl.items(): d, X[c] = timed(f, a); T[c] = [d]
busy = (time.process_time() - cpu0) / (time.perf_counter() - w0)
for _ in range(reps):
    for c, a in cl.items(): T[c].append(timed(f, a)[0])
same = [timed(f, cl["04"])[0] for _ in range(8)]
others = oth.stop()
print(json.dumps(dict(others=others, kind=kind, name=name, threads=threads, tag=os.environ.get("TAG", ""), load=load, first_run=first_run, T=T, same=same,
    busy_cores=busy, n_os_threads=psutil.Process().num_threads(), audio={c: len(a)/16000 for c, a in cl.items()}, bg=bg, base=m0, loaded=m1,
    after=mem(), regions=regions(), landed=o[0].backend if kind not in ("ort", "fw") else kind, text=X)), flush=True)
```

**`scripts/rows.py`**

```python
import random, subprocess, sys, os, time
from pathlib import Path
R = Path(__file__).resolve().parent.parent; rnd = int(sys.argv[1]); reps = "1"
C = [("metal", m, 0) for m in ("v2-q8", "v2-q4", "110m-q8", "whisper-small.en-q8")]
C += [("cpu", m, t) for m in ("v2-q8", "v2-q4", "110m-q8", "whisper-small.en-q8") for t in (0, 4, 8)]
C += [(k, n, t) for k, n in (("ort", "v2-int8"), ("fw", "distil-small.en")) for t in (0, 4, 8)]
J = [("venv", c) for c in C] + [("venv-lock", ("ort", "v2-int8", 0)), ("venv-lock", ("fw", "distil-small.en", 0))]
if rnd > 1: J = [j for j in J if not (j[1][0] == "cpu" and "whisper" in j[1][1]) and j[1] != ("fw", "distil-small.en", 4)]
random.Random(rnd).shuffle(J)
for v, (k, n, t) in J:
    p = subprocess.run([R/v/"bin/python", R/"scripts/row.py", k, n, str(t), reps], capture_output=True, text=True, env=dict(os.environ, TAG=v))
    if p.returncode: print("FAILED", v, k, n, t, p.stderr[-400:], flush=True); continue
    open(R/f"logs/rows-{rnd}.jsonl", "a").write(p.stdout.strip().splitlines()[-1] + "\n")
    print("ok", v, k, n, t, flush=True)
```

**`scripts/rows2.py`**

```python
import random, subprocess, sys, os
from pathlib import Path
R = Path(__file__).resolve().parent.parent; rnd = int(sys.argv[1])
C = [("wavo-gpu", "v2-q8", 0, ""), ("wavo-ane", "v2-q8", 0, "")] + [("metal", m, 0, "") for m in ("v2-q8", "v2-q4", "110m-q8")]
C += [(k, n, t, "") for k, n in (("wavo-cpu", "v2-q8"), ("cpu", "v2-q8"), ("cpu", "v2-q4"), ("cpu", "110m-q8"), ("ort", "v2-int8")) for t in (0, 4, 8)]
C += [("wavo-cpu", "v2-q8", 4, "portable"), ("wavo-cpu", "v2-q8", 8, "portable"), ("wavo-gpu", "v2-q8", 0, "portable")]
random.Random(100 + rnd).shuffle(C)
for k, n, t, tag in C:
    env = dict(os.environ, TAG=tag)
    if tag: env["WAVO_KERNELS"] = tag
    p = subprocess.run([sys.executable, R/"scripts/row.py", k, n, str(t), "1"], capture_output=True, text=True, env=env)
    if p.returncode: print("FAILED", k, n, t, p.stderr[-400:], flush=True); continue
    open(R/f"logs/rows-w{rnd}.jsonl", "a").write(p.stdout.strip().splitlines()[-1] + "\n"); print("ok", rnd, k, n, t, tag, flush=True)
```

**`scripts/first.py`**

```python
import sys
from common import *
key = sys.argv[1]; bg = background()
import transcribe_cpp as t
log = []; t0 = time.perf_counter()
t.set_log_callback(lambda l, m: log.append((round(time.perf_counter() - t0, 3), m.strip())))
m = t.Model(str(GGUF[key]), backend="metal"); s = m.session(); load = time.perf_counter() - t0
cl = clips(["00"] + CLIPS); f = lambda a: s.run(a, language="en").text
runs = [(c, round(timed(f, cl[c])[0], 3)) for c in ["00", "00"] + CLIPS]
print("FIRST", key, "load", round(load, 3), "runs", runs, "bg", bg, flush=True)
for a, b in log:
    if "loaded 37" in b or "warn" in b.lower() or "error" in b.lower(): print("  ", a, b[:160])
```

**`scripts/newapp.py`**

```python
"""First Metal run of an app this Mac has never seen: Python inside a throwaway .app with a new bundle ID,
because macOS keeps compiled Metal shaders per bundle ID."""
import plistlib, shutil, subprocess, sys, sysconfig, uuid, os
from pathlib import Path
R = Path(__file__).resolve().parent.parent; kind, key = sys.argv[1:3]
bid = "local.bench-agentx." + uuid.uuid4().hex[:8]; app = R/"apps"/f"{bid}.app/Contents"; (app/"MacOS").mkdir(parents=True)
py = Path(sys.executable).resolve(); shutil.copy2(py, app/"MacOS/python")
os.symlink(py.parent.parent/"lib", app/"lib")
plistlib.dump({"CFBundleIdentifier": bid, "CFBundleExecutable": "python", "CFBundlePackageType": "APPL", "CFBundleName": bid, "LSUIElement": True}, open(app/"Info.plist", "wb"))
env = dict(os.environ, PYTHONHOME=str(py.parent.parent), PYTHONPATH=sysconfig.get_paths()["purelib"])
cache = Path(subprocess.run(["getconf", "DARWIN_USER_CACHE_DIR"], capture_output=True, text=True).stdout.strip())/bid
for n in ("first process ", "second process"):
    p = subprocess.run([app/"MacOS/python", R/"scripts/newapp_run.py", key, kind], capture_output=True, text=True, env=env)
    print(n, kind, key, p.stdout.strip() or p.stderr[-300:], "| cache dir", cache.is_dir(), flush=True)
shutil.rmtree(app.parent); shutil.rmtree(cache, ignore_errors=True)
```

**`scripts/newapp_run.py`**

```python
import sys
from common import *
cl = clips(["00"] + CLIPS); t = time.perf_counter(); kind = sys.argv[2] if len(sys.argv) > 2 else "metal"
if kind == "metal": import transcribe_cpp
i = time.perf_counter() - t
t = time.perf_counter(); o, f = make(kind, sys.argv[1]); l = time.perf_counter() - t
r = [round(timed(f, cl[c])[0], 3) for c in ["00", "00"] + CLIPS]
print(f"import {i:.2f} load {l:.3f} first {r[0]} second {r[1]} then ten new lengths {r[2:]}" + (" | " + o.backend[:110] if kind == "wavo-prepare" else ""))
```

**`scripts/update.py`**

```python
"""Same bundle ID and path, new app version and freshly copied libraries: does an app update recompile?"""
import os, plistlib, shutil, subprocess, sys, sysconfig, uuid
from pathlib import Path
R = Path(__file__).resolve().parent.parent; bid = "local.bench-agentx." + uuid.uuid4().hex[:8]; root = R/"apps"/f"{bid}.app"; app = root/"Contents"
py = Path(sys.executable).resolve(); site = Path(sysconfig.get_paths()["purelib"])
cache = Path(subprocess.run(["getconf", "DARWIN_USER_CACHE_DIR"], capture_output=True, text=True).stdout.strip())/bid
KIND = sys.argv[1]
for v in ("1.0", "2.0"):
    shutil.rmtree(root, ignore_errors=True); (app/"MacOS").mkdir(parents=True); shutil.copy(py, app/"MacOS/python"); os.symlink(py.parent.parent/"lib", app/"lib")
    for d in site.glob("transcribe_cpp*"): shutil.copytree(d, app/"Resources"/d.name, copy_function=shutil.copy)
    plistlib.dump({"CFBundleIdentifier": bid, "CFBundleExecutable": "python", "CFBundlePackageType": "APPL", "CFBundleVersion": v, "CFBundleShortVersionString": v}, open(app/"Info.plist", "wb"))
    for n in (1, 2):
        p = subprocess.run([app/"MacOS/python", R/"scripts/newapp_run.py", "v2-q8", KIND], capture_output=True, text=True, env=dict(os.environ, PYTHONHOME=str(py.parent.parent), PYTHONPATH=f"{app/'Resources'}:{site}"))
        print("version", v, "process", n, p.stdout.strip()[:75] + p.stdout.strip()[-110:] or p.stderr[-200:], flush=True)
shutil.rmtree(root); shutil.rmtree(cache, ignore_errors=True)
```

**`scripts/lengths.py`**

```python
import sys
from common import *
kind, key, gap = sys.argv[1], sys.argv[2], float(sys.argv[3])
cl = clips(["00"] + CLIPS); oth = Others().start()
o, f = make(kind, key); first = timed(f, cl["00"])[0]; second = timed(f, cl["00"])[0]
new = {c: timed(f, cl[c])[0] for c in CLIPS}
again = {c: st.median(timed(f, cl[c])[0] for _ in range(4)) for c in CLIPS}
one = [timed(f, cl["04"])[0] for _ in range(10)]
rest = []
for _ in range(4):
    time.sleep(gap); rest.append(timed(f, cl["04"])[0])
r = lambda x: [round(v, 3) for v in x]
print("LEN", kind, key, "first/second run after load", r([first, second]), "| new lengths", r(new.values()), "med", round(st.median(new.values()), 3),
      "| same clips again", r(again.values()), "med", round(st.median(again.values()), 3), "| 8.1s x10", r([min(one), st.median(one), max(one)]),
      f"| 8.1s after {gap:.0f}s idle", r(rest), "|", oth.stop(), flush=True)
```

**`scripts/idle.py`**

```python
from common import *
a = clips(["04"])["04"]
for k, n in (("ort", "v2-int8"), ("cpu", "110m-q8"), ("metal", "v2-q4"), ("metal", "110m-q8")):
    o, f = make(k, n); f(a); hot = st.median(timed(f, a)[0] for _ in range(8)); r = []
    for _ in range(3): time.sleep(8); r.append(round(timed(f, a)[0], 3))
    print(f"IDLE {k} {n} 8.1 s clip back to back {hot:.3f}, after 8 s idle {r}", flush=True)
```

**`scripts/idle3.py`**

```python
"""An 8.1 s clip back to back, then after idle gaps: how a dictation finds the hardware."""
from common import *
import random
a = clips(["04"])["04"]; rnd = int(sys.argv[1]); C = [("wavo-gpu", "v2-q8"), ("wavo-ane", "v2-q8"), ("metal", "v2-q8"), ("metal", "v2-q4"), ("metal", "110m-q8"), ("wavo-cpu", "v2-q8"), ("ort", "v2-int8")]
random.Random(rnd).shuffle(C)
for k, n in C:
    p = os.fork()
    if p == 0:
        o, f = make(k, n); f(a); hot = [round(timed(f, a)[0], 3) for _ in range(8)]; r = {}
        for g in (2, 8, 8, 8, 40): time.sleep(g); r.setdefault(g, []).append(round(timed(f, a)[0], 3))
        print(json.dumps(dict(k=k, n=n, hot=round(st.median(hot), 3), r=r)), flush=True); os._exit(0)
    os.waitpid(p, 0)
```

**`scripts/published.py`**

```python
from common import *
cl = clips(["jfk", "dots"])
for b, ks in (("metal", GGUF), ("wavo-gpu", ["v2-q8", "whisper-small.en-q8"]), ("wavo-ane", ["v2-q8"]), ("cpu", GGUF), ("wavo-cpu", ["v2-q8"])):
    for k in ks:
        o, f = make(b, k); r = []
        for c in ("jfk", "dots"):
            f(cl[c]); r.append(st.mean(timed(f, cl[c])[0] for _ in range(3)))
        print(f"PUB {b:6}{k:20} jfk {r[0]*1000:.0f} ms  dots {r[1]*1000:.0f} ms", flush=True); o[1].close(); o[0].close()
o, f = ort_v2(8)
for c in cl: f(cl[c]); print("PUB ort t=8", c, round(1000*st.mean(timed(f, cl[c])[0] for _ in range(3))))
print(f(cl["jfk"]))
```

**`scripts/evict.py`**

```python
"""Drop a file from the page cache without sudo: msync(MS_INVALIDATE) on a shared mapping, verified by mincore."""
import ctypes, mmap, os, sys, time
L = ctypes.CDLL(None, use_errno=True)
L.mmap.restype = ctypes.c_void_p; L.mmap.argtypes = [ctypes.c_void_p, ctypes.c_size_t] + [ctypes.c_int] * 3 + [ctypes.c_int64]
for f in (L.msync,): f.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_int]
L.mincore.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_char_p]; L.munmap.argtypes = [ctypes.c_void_p, ctypes.c_size_t]
def _map(p, fn):
    n = os.path.getsize(p); fd = os.open(p, os.O_RDONLY); a = L.mmap(None, n, 1, 1, fd, 0); assert a and a != 2**64 - 1
    try: return fn(a, n)
    finally: L.munmap(a, n); os.close(fd)
def cached(p):
    def fn(a, n):
        k = (n + 16383) // 16384; v = ctypes.create_string_buffer(k); assert L.mincore(a, n, v) == 0
        return sum(1 for b in v.raw[:k] if b & 1) / k
    return _map(str(p), fn)
def evict(p):
    def fn(a, n): assert L.msync(a, n, 2) == 0, ctypes.get_errno()
    _map(str(p), fn)
def warm(p):
    with open(p, "rb", buffering=0) as f:
        while f.read(1 << 24): pass
if __name__ == "__main__":
    p = sys.argv[1]; warm(p); a = cached(p); evict(p); b = cached(p)
    t = time.perf_counter(); warm(p); d = time.perf_counter() - t
    print(f"cached after read {a:.2f}, after evict {b:.2f}, reread {os.path.getsize(p)/1e9/d:.1f} GB/s")
```

**`scripts/load.py`**

```python
import sys
from common import *
kind, name = sys.argv[1], sys.argv[2]; a = wav(ROOT/"audio/02.wav")
t = time.perf_counter()
if kind == "ort": import onnx_asr, onnxruntime
elif kind == "fw": import faster_whisper
elif not kind.startswith("wavo"): import transcribe_cpp
i = time.perf_counter() - t
t = time.perf_counter(); o, f = make(kind, name, 0); l = time.perf_counter() - t; r = timed(f, a)[0]; r2 = timed(f, a)[0]
print("RES", i, l, r, r2)
```

**`scripts/loads.py`**

```python
from common import *
from evict import evict, cached, warm
MLC = lambda: [p for p in (Path.home()/"Library/Caches/wavo").rglob("*") if p.is_file() and p.stat().st_size > 1 << 20]
C = [tuple(x.split(":")) for x in sys.argv[1:]]
for k, n in C:
    fs = [GGUF[n]] + (MLC() if k == "wavo-ane" else []) if n in GGUF else list(ONNX.glob("*.onnx")) if k == "ort" else [FW/"model.bin"]
    R = {"cold": [], "warm": []}; left = []
    for _ in range(5):
        for s in R:
            for x in fs: evict(x) if s == "cold" else warm(x)
            if s == "cold": left.append(max(cached(x) for x in fs))
            p = subprocess.run([sys.executable, str(ROOT/"scripts/load.py"), k, n], capture_output=True, text=True)
            R[s].append([float(x) for x in next(l for l in p.stdout.splitlines() if l.startswith("RES")).split()[1:]])
    for s, r in R.items():
        i, l, f, f2 = (st.median(c) for c in zip(*r)); tot = [x[1] + x[2] for x in r]
        print(f"LOAD {k:6}{n:16}{s:5} import {i:.2f} load {l:.3f} first {f:.3f} second {f2:.3f} | load+first median {st.median(tot):.3f} [{min(tot):.3f}-{max(tot):.3f}]", f"cached at start {max(left):.3f}" if s == "cold" else "", flush=True)
```

**`scripts/sysmem.py`**

```python
import sys
from common import *
kind, name, idle = sys.argv[1], sys.argv[2], int(sys.argv[3])
def system():
    v = subprocess.run(["vm_stat"], capture_output=True, text=True).stdout
    g = subprocess.run(["ioreg", "-r", "-d", "1", "-c", "IOAccelerator"], capture_output=True, text=True).stdout
    page = lambda k: round(int(re.search(k + r":\s+(\d+)", v)[1]) * 16384 / 2**20)
    return {"anonymous": page("Anonymous pages"), "wired": round(int(re.search(r"wired down:\s+(\d+)", v)[1]) * 16384 / 2**20), "gpu_in_use": round(int(re.search(r'"In use system memory"=(\d+)', g)[1]) / 2**20)}
cl = clips(["00", "07"]); time.sleep(2); s0 = system()
def show(w):
    s = system(); print(f"{kind:6}{name:20}{w:22} process {mem()} | system anonymous {s['anonymous']-s0['anonymous']:+} wired {s['wired']-s0['wired']:+} gpu_in_use {s['gpu_in_use']-s0['gpu_in_use']:+}", flush=True)
o, f = make(kind, name); show("after load")
f(cl["00"]); show("after a 2.6 s clip")
for _ in range(4): f(cl["07"])
show("after four 21.9 s clips")
t0 = time.perf_counter()
while time.perf_counter() - t0 < idle:
    time.sleep(30); show(f"idle {time.perf_counter()-t0:.0f} s")
if idle: print("first clip after the idle spell", round(timed(f, cl["00"])[0], 3), "second", round(timed(f, cl["00"])[0], 3)); show("after it")
if len(sys.argv) > 4: print("\n".join(regions()))
if kind not in ("ort", "fw"): o[1].close(); o[0].close(); time.sleep(1); show("model closed")
```

**`scripts/wer_prep.py`**

```python
import sys, pickle
from pathlib import Path
sys.path.insert(0, sys.argv[1] + "/scripts")
import bench_parakeet as b
S = b.load_wer_samples()[:73]
pickle.dump(S, open(Path(__file__).resolve().parent.parent/"audio/wer.pkl", "wb"))
print(len(S), sum(len(a) for a, _ in S)/16000, sum(len(b.normalize(r)) for _, r in S))
```

**`scripts/wer.py`**

```python
import sys, pickle
sys.path.insert(0, sys.argv[1] + "/scripts")
import bench_parakeet as b
from common import *
kind, name = sys.argv[2], sys.argv[3]
o, f = make(kind, name, 4)
S = pickle.load(open(ROOT/"audio/wer.pkl", "rb")); e = w = 0; hyps = []
for a, r in S:
    h = f(a); ref = b.normalize(r); hyps.append(h); e += b.edits(ref, b.normalize(h)); w += len(ref)
json.dump(hyps, open(ROOT/f"logs/hyp-{kind}{os.environ.get("TAG","")}-{name}.json", "w"))
print(f"WER {kind}{os.environ.get("TAG","")} {name}: n={len(S)} edits {e}/{w} = {100*e/w:.2f}%", flush=True)
```

**`scripts/coexist.py`**

```python
import sys
sys.path.insert(0, sys.argv[1])
import importlib.metadata as im; im.version = lambda n, v=im.version: "0.7.0" if n == "cadent" else v(n)
from common import *
order = sys.argv[2]; pcm = clips(["jfk", "04"])
QWEN = next(Path.home().glob(".cache/huggingface/hub/models--unsloth--Qwen3-4B-Instruct-2507-GGUF/snapshots/*/Qwen3-4B-Instruct-2507-Q4_K_M.gguf"))
H = {}
def asr():
    if "a" not in H: H["a"] = engine("v2-q4", "metal")
    (m, s), f = H["a"]; r = [timed(f, pcm[c]) for c in ("jfk", "04", "04")]
    return m.backend, [round(x[0], 3) for x in r], r[1][1]
def llm():
    from cadent.cleanup import Cleaner
    if "l" not in H: H["l"] = Cleaner(str(QWEN)); H["l"].load()
    c = H["l"]; r = [timed(c.clean, "um so I looked over the the pull request this morning and uh the refactor is cleaner than the original") for _ in range(3)]
    return c.landed_on, [round(x[0], 3) for x in r], r[-1][1]
for step in order:
    t = time.perf_counter(); x = {"a": asr, "l": llm}[step](); print("STEP", step, f"{time.perf_counter()-t:.2f}s", x, flush=True)
import ctypes as C
d = C.CDLL(None); d._dyld_get_image_name.restype = C.c_char_p
L = [d._dyld_get_image_name(i).decode() for i in range(d._dyld_image_count())]
for p in L:
    if "ggml" in p or "libllama" in p or "libtranscribe" in p: print("LOADED", p.split("site-packages/")[-1])
print("mem", mem())
if len(sys.argv) > 3:
    if "a" in H: H["a"][0][1].close(); H["a"][0][0].close()
    if "l" in H: H["l"]._llm.close(); H["l"].unload()
    print("CLOSED both")
```

**`scripts/coexist2.py`**

```python
"""wavo and the cleanup LLM in one process, as coexist.py, then both at once from two threads."""
import sys, threading
sys.path.insert(0, sys.argv[1])
import importlib.metadata as im; im.version = lambda n, v=im.version: "0.7.0" if n == "cadent" else v(n)
from common import *
kind, order = sys.argv[2], sys.argv[3]; cl = clips(["jfk", "04"]); H = {}
QWEN = next(Path.home().glob(".cache/huggingface/hub/models--unsloth--Qwen3-4B-Instruct-2507-GGUF/snapshots/*/Qwen3-4B-Instruct-2507-Q4_K_M.gguf"))
RAW = "um so I looked over the the pull request this morning and uh the refactor is cleaner than the original"
def asr():
    if "a" not in H: H["a"] = make(kind, "v2-q8")
    return H["a"][1](cl["jfk"])
def llm():
    from cadent.cleanup import Cleaner
    if "l" not in H: H["l"] = Cleaner(str(QWEN)); H["l"].load()
    return H["l"].clean(RAW)
F = {"a": asr, "l": llm}
for s in order: t = time.perf_counter(); x = F[s](); print("STEP", s, round(time.perf_counter() - t, 2), x[:70], flush=True)
want = {k: F[k]() for k in F}; assert H["l"].landed_on == "gpu" and want["l"] != RAW
def alone(k, n=20): return st.median(timed(lambda _: F[k](), 0)[0] for _ in range(n))
base = {k: alone(k) for k in F}; same, ts = {"a": 0, "l": 0}, {"a": [], "l": []}; end = time.perf_counter() + 15
def many(k):
    while time.perf_counter() < end: d, x = timed(lambda _: F[k](), 0); ts[k].append(d); same[k] += x == want[k]
T = [threading.Thread(target=many, args=(k,)) for k in F]; [t.start() for t in T]; [t.join() for t in T]
print(kind, order, "both at once 15 s:", {k: f"{same[k]}/{len(ts[k])} same, median {st.median(ts[k]):.3f} against {base[k]:.3f} alone" for k in F}, "mem", mem(), flush=True)
if len(sys.argv) > 4: H["l"]._llm.close(); H["a"][0][1].close(); H["a"][0][0].close(); print("CLOSED")
```

**`scripts/exitopen.py`**

```python
import sys
from common import *
kind, name, how = sys.argv[1:4]
o, f = make(kind, name); f(clips(["02"])["02"])
if how == "close": o[1].close(); o[0].close()
if how == "leak": ctypes.pythonapi.Py_IncRef(ctypes.py_object(o)); [ctypes.pythonapi.Py_IncRef(ctypes.py_object(x)) for x in (o if isinstance(o, tuple) else ())]
print("done", flush=True)
```

**`scripts/wavo_first.py`**

```python
import sys
from common import *
kind, name = sys.argv[1:3]; cl = clips(["00"] + CLIPS)
try:
    t = time.perf_counter(); o, f = wavo(name, kind); l = time.perf_counter() - t
    r = [round(timed(f, cl[c])[0], 3) for c in ["00", "00"] + CLIPS]
    print(f"{kind} {name} load {l:.3f} first {r[0]} second {r[1]} then ten new lengths {r[2:]} | {o.backend} | {f(cl['04'])[:60]!r}", flush=True)
except RuntimeError as e: print(kind, name, "FAILED", str(e)[:300])
```

**`scripts/mkcrates.sh`**

```sh
# writes bench-rs/ from parts/; run from the scratch directory
P=parts; B=bench-rs
REL='[workspace]
[profile.release]
lto = "thin"
codegen-units = 1'
crate() { mkdir -p $B/$1/src; printf '[package]\nname = "%s"\nversion = "0.0.0"\nedition = "2021"\n%b[dependencies]\n%b\n%s\n' "$1" "$2" "$3" "$REL" > $B/$1/Cargo.toml; }
crate wavo-c '[lib]\ncrate-type = ["cdylib"]\n' 'wavo = { path = "../../crates/wavo-threads", default-features = false }\n'
cat $P/shim.rs $P/wavo.rs > $B/wavo-c/src/lib.rs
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
T='transcribe_cpp::Model::load(&a[1]).unwrap().session().unwrap().run(&pcm, &Default::default()).unwrap().text'
size base '' '(&a[1], pcm.len()).1'
size wavo 'wavo = { version = "=0.11.1", default-features = false }\n' 'wavo::Model::load(&a[1]).unwrap().transcribe(&pcm).unwrap().text'
size tcpp 'transcribe-cpp = { version = "=0.6.0", default-features = false }\n' "$T"
size tcpp-metal 'transcribe-cpp = { version = "=0.6.0", default-features = false, features = ["metal"] }\n' "$T"
crate coexist '' 'wavo = { version = "=0.11.1", default-features = false }\nllama-cpp-2 = { version = "=0.1.161", default-features = false, features = ["metal"] }\n'
cp $P/coexist.rs $B/coexist/src/main.rs
```

**`parts/wavo.rs`**

```rust
type Handle = wavo::Model;
fn load(p: &str, kind: &str, threads: usize) -> Res<(Handle, String)> {
    if threads > 0 { std::env::set_var("WAVO_BENCH_THREADS", threads.to_string()); }
    let mut steps = String::new();
    if kind == "prepare" {
        let t = std::time::Instant::now();
        let ok = wavo::Model::prepare(p, |s| { steps += &format!("{s:?} at {:.2}s, ", t.elapsed().as_secs_f64()); std::ops::ControlFlow::Continue(()) })?;
        steps += &format!("prepared {ok} at {:.2}s; ", t.elapsed().as_secs_f64());
    }
    let b = match kind { "cpu" => wavo::Backend::Cpu, "gpu" => wavo::Backend::Gpu, "auto" => wavo::Backend::Auto, _ => wavo::Backend::NeuralEngine };
    let m = wavo::Model::load_with(p, b)?;
    let d = format!("{steps}{:?}", m.device()); Ok((m, d))
}
fn run(m: &Handle, pcm: &[f32], words: &str) -> Res<String> {
    let mut o = wavo::Options::default(); o.hotwords = words.split(',').filter(|w| !w.is_empty()).map(Into::into).collect();
    Ok(m.transcribe_with(pcm, &o)?.text)
}
```
