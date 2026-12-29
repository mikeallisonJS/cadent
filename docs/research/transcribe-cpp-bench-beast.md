# transcribe.cpp on beast: Windows, i9-13900KS, RTX 4090 (measured, 2026-12-28)

Measurements for the open questions in [`transcribe-cpp-engine.md`](transcribe-cpp-engine.md) §9
and [`native-host-language.md`](native-host-language.md) §9, taken on an idle Windows desktop.

## Rig

- Intel Core i9-13900KS (8 P-cores + 16 E-cores, 32 threads), 128 GB, Windows 11 Pro 26100.9711,
  "Balanced" power plan.
- NVIDIA GeForce RTX 4090 (24 GB), driver 621.14.
- CPython 3.12. `transcribe-cpp` and `transcribe-cpp-native` 0.6.0, `transcribe-cpp-native-cu12`
  0.6.0 (GitHub Release wheel), `onnx-asr` 0.13.0, `onnxruntime` 1.32.0 (CPU),
  `onnxruntime-directml` 1.24.4, `onnxruntime-gpu` 1.32.0 with its CUDA 13 wheels,
  `faster-whisper` 1.2.1 on `ctranslate2` 4.9.5, `llama-cpp-python` 0.3.38 (Vulkan wheel).
- **Load beside the runs.** Desktop, Docker, Creative Cloud, an audio mixer and the installed
  Cadent were running and were left alone: about 5% of the CPU, with one-second samples up to 26%.
  The GPU was at 0% with 3.6 GB of its memory taken. LM Studio was open with no model loaded.
- **Stability.** The box had bugchecked four times in the early hours of the same day.

Times are seconds, `best / median`.

## Question 6: Parakeet v2 on a CPU

**It is slower than ONNX Runtime at equal thread counts on an idle machine too.** Six runs per
clip after a warm-up, one process per row; the first two models are the median of three processes.
ONNX files are the publisher's current ones (`13288b36`).

| | threads | 3.5 s clip | 11.0 s (`jfk`) | 19.1 s |
|---|---|---|---|---|
| ONNX Runtime, v2 int8 | 4 | 0.079 / 0.083 | 0.201 / 0.296 | 0.425 / 0.493 |
| engine, v2 Q8_0 | 4 | 0.177 / 0.192 | 0.505 / 0.538 | 0.905 / 0.952 |
| engine, v2 Q4_K_M | 4 | 0.159 / 0.172 | 0.451 / 0.496 | 0.781 / 0.847 |
| engine, 110M Q8_0 | 4 | 0.047 / 0.048 | 0.131 / 0.158 | 0.256 / 0.267 |
| ONNX Runtime, v2 int8 | 8 | 0.072 / 0.099 | 0.245 / 0.255 | 0.391 / 0.428 |
| engine, v2 Q8_0 | 8 | 0.114 / 0.127 | 0.310 / 0.340 | 0.567 / 0.620 |
| engine, v2 Q4_K_M | 8 | 0.111 / 0.115 | 0.282 / 0.287 | 0.480 / 0.493 |
| engine, 110M Q8_0 | 8 | 0.034 / 0.039 | 0.094 / 0.103 | 0.159 / 0.177 |

