# transcribe.cpp against ONNX Runtime on an AMD laptop, Windows (bench, 2026-12-28)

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

Audio is `samples/jfk.wav` (11.0 s) and the ten SAPI clips `scripts/bench_cpu_stt.py --make-set`
writes (1.4 to 56.9 s).

## 1. CPU: Parakeet v2 (question 6)

**Yes, the engine really is slower.** Parakeet v2 at Q8_0 takes 2.1 to 2.5 times as long as ONNX
Runtime's int8 at the 11 s and 34 s lengths, at Q4_K_M about 1.5 to 1.7 times. The 110M model is
faster than ONNX Runtime's v2.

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

`pair.py` as §8 has it, with no pinning, gave two different answers within the hour. 11 s clip, 4
threads, medians:

| | ONNX Runtime v2 | engine v2 Q8_0 | ratio |
|---|---|---|---|
| unpinned, first run | 0.173 s | 0.595 s | 3.4 |
| unpinned, about an hour later, two runs | 0.266, 0.274 s | 0.586, 0.587 s | 2.2, 2.1 |
| pinned, 4 physical cores, die 1 (two runs) | 0.238, 0.247 s | 0.561, 0.624 s | 2.4, 2.5 |
| pinned, 2 cores and their SMT siblings (two runs) | 0.374, 0.365 s | 1.000, 0.920 s | 2.7, 2.5 |
| pinned, 4 physical cores, die 2 (two runs) | 0.369, 0.251 s | 1.236, 1.271 s | 3.3, 5.1 |

ONNX Runtime alone went as low as 0.161 s and as high as 0.348 s for that clip, unpinned. The
second die was much worse for the engine; why was not established. AMD's power service
(`amdpmfservice.exe`) reapplied its policy about 1,000 times in the hour, so clocks were moving
too. **No configuration had the engine ahead or level**, which is why the direction is safe and the
exact ratio is not.

Two suspicions that did not hold up: ONNX Runtime 1.24.4 was no slower than 1.32.0 when the two
ran close together early on (0.161 against 0.183 s), and a clip length ONNX Runtime had not seen
costs nothing extra on the CPU (0.159 s on first sight, 0.166 s after, eight lengths).

### Beside the earlier numbers for this chip

`linux-parakeet-cpu-bench.md` §2 emulated a 4-core box by pinning to logical CPUs 0 to 7 with 4
threads. The same pin here, ONNX Runtime v2:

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
