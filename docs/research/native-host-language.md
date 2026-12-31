# A lean Cadent: host language and a UI without Qt (research, 2026-12-28)

Companion to [`transcribe-cpp-engine.md`](transcribe-cpp-engine.md). That note asks whether
Cadent should adopt `transcribe.cpp`. This one asks what a lean Cadent would be: which language
hosts the engine, what draws the interface once Qt is gone, and what a rewrite buys in numbers.

**The premise.** Cadent does not have to stay Python, and it does not have to keep Qt. The
criteria, in order: memory while idle and with a model loaded; CPU while idle; download and
installed size; time from launch to ready. Keeping the existing Qt code is worth nothing in
itself. Keeping the behaviour the platform adapters and ADRs encode still matters, because that
is what makes dictation work inside other people's apps.

**Stack context.** Cadent 0.7.0 at `a78c197`: 16,054 lines of Python under `cadent/`, of which
about 6,000 are the Qt Widgets UI and 5,236 the platform adapters; 15,271 lines of tests.
Engine facts are from tag [`v0.6.0`](https://github.com/handy-computer/transcribe.cpp/tree/v0.6.0)
of `handy-computer/transcribe.cpp`; links marked **E** are paths under it. Crate versions are
from the crates.io API on 2026-12-28.

**What was measured, and where.** Everything in §1 and §3 marked "q" ran on q: AMD Ryzen
Embedded V1500B (4 cores / 8 threads), 31 GB, Arch Linux, no display; commands in §7. Its
memory figures do not depend on how busy the box was. The Windows and macOS figures are from
three follow-up benches: `transcribe-cpp-bench-beast.md` (PRs #245 and #248; an i9-13900KS with an RTX
4090), `transcribe-cpp-bench-minibeast.md` (PR #243; a Ryzen AI Max+ 395 laptop) and
`transcribe-cpp-bench-agentx.md` (PR #246; an M1 Max), cited as **[B]**, **[M]** and **[A]**.
Cadent itself has been measured running on Linux and Windows only; it was not installed on the
Mac.

**Naming.** Other dictation apps are described, not named, as in `vocab-biasing.md`; §4 gives
the commit and file each claim was read from.

## Verdict

**A lean Cadent is a Rust program with no toolkit resident in memory: a small process that owns
the tray, the hotkey, the microphone, the overlay and text injection through OS APIs, with the
speech engine and the cleanup model each in a worker process, and a settings window that exists
only while it is open.**

- **Most of the weight is not Python and not Qt.** With Parakeet v2 loaded, today's Cadent
  holds 1,015 MiB on Linux, of which about 910 is ONNX Runtime's copy of the model, and commits
  1,974 MiB on Windows. Swapping the speech runtime for `transcribe.cpp` cuts the runtime's
  anonymous memory by about 730 MiB on Linux; the weights then sit in file-backed pages the OS
  can reclaim, about 500 MiB of them for the default Q4_K_M file. The runtimes it replaces are
  47 to 48% of the installed app. Net of the engine that takes their place, the app shrinks by
  about 44% on macOS and 35% on Windows, and the download by about 35% and 30% (§1; companion
  note §6). That lever is language-independent and is the first thing to pull.
- **Qt is the second lever, Python the third.** Idle with no model, Cadent holds 105 MiB: about
  13 for the interpreter, 27 for numpy, PortAudio and Cadent's own non-UI code, and 65 for Qt
  and the UI. A Rust process doing the resident job (tray registration, audio host) measured
  5.8 MiB.
- **"Rust" does not mean lean, and neither does "native-drawn".** The two largest Rust apps on
  this engine hold about 335 MiB and 219 MiB on the same box with their first-run windows up,
  against Cadent's 105 MiB in the same state. A one-window `egui` program measured 162 MiB,
  three times a PySide6 window, because a GPU context is expensive; a `slint` window drawn in
  software measured 22 MiB. What is lean is software drawing, and no toolkit resident at all.
- **A webview shell is heavy where it must be bundled.** On Linux it is 131 MB of the largest
  app's unpacked build and about 195 MiB of its memory. On Windows and macOS the OS
  supplies it and those apps' installers are 14 to 16 MiB; their memory there is unmeasured
  (§9).
- **C++ loses its reason.** Its case was keeping the Qt UI. Without that it offers the same
  hand work as Rust, with one four-star app as prior art instead of a field of them.
- **A pure-Rust speech engine exists, was measured on four machines, and is not in the plan.**
  `wavo` reads the same Parakeet file as `transcribe.cpp` and builds with cargo alone. It is
  faster on an x86 CPU with VNNI and on an NVIDIA GPU, slower on a Radeon, level on Metal, and
  holds two to five times the memory, which is the first criterion here. `transcribe.cpp`
  stays the engine. What the exercise leaves behind is one rule: the speech seam should not
  assume ggml or a worker, which costs nothing to honour (§2, §6, §8).
- The evidence separates Rust from C++ and from a webview design. Between **Rust** and
  **Python with Qt removed** it gives a measured gap rather than a verdict: about 34 MiB of idle
  memory, about 19 MiB of download and about 0.7 s of start-up, for the price of porting 10,000
  lines that already work. The stated preference, a leaner application over keeping what
  exists, settles it for Rust; §8 names the prototype that would show whether the gap is real,
  and the bar it has to clear.

## 1. What Cadent costs today

### Memory and idle CPU (measured, q)

Cadent run from source at `a78c197` with the offscreen Qt platform and the fallback platform
adapter, because q has no display. That leaves out the hotkey hook and the portal thread, so
read these as a floor. Each row is the process after it settled, sampled for two minutes or
more.

| State | RSS | of which anonymous (`Pss_Anon`) | Idle CPU |
|---|---|---|---|
| Idle, first-run wizard up, no speech model | 105 MiB | 48 MiB | 0.1 to 0.3% of one core |
| `distil-small.en` loaded (the default model; CTranslate2, CPU) | 583 MiB | 395 MiB | 0.2% |
| `parakeet-tdt-0.6b-v2` loaded (the recommended model; ONNX Runtime, CPU) | 1,015 MiB | 937 MiB | 0.2% |

Where the idle 105 MiB goes, by importing the parts separately:

| | RSS |
|---|---|
| Python interpreter, nothing imported | 13 MiB |
| + numpy | 29 MiB |
| + `sounddevice` (PortAudio) | 35 MiB |
| + all of Cadent's non-UI modules (config, audio, inject, hotkey, vocabulary, history, pipeline, stt, cleanup) | **40 MiB** |
| Cadent idle, with PySide6 and the UI | 105 MiB |

So Qt and the UI code are about 65 MiB of idle memory, Python and Cadent's logic about 40. The
speech libraries import lazily and cost nothing until a model loads.

Where the loaded memory goes, one runtime per process, after four transcriptions of an 11 s
clip (each figure includes about 30 MiB of Python and numpy):

| Runtime and model | RSS | anonymous (`Pss_Anon`) | file-backed (`Pss_File`) |
|---|---|---|---|
| ONNX Runtime, Parakeet v2 int8 (today) | 1,172 MiB | **1,130 MiB** | 31 MiB |
| transcribe.cpp, Parakeet v2 Q8_0 | 1,168 MiB | **393 MiB** | 762 MiB |
| transcribe.cpp, Parakeet v2 Q4_K_M | 913 MiB | 404 MiB | 496 MiB |
| transcribe.cpp, `parakeet-tdt_ctc-110m` Q8_0 | 385 MiB | 168 MiB | 205 MiB |
| faster-whisper, `distil-small.en` int8 (today's default) | 420 MiB | 348 MiB | 60 MiB |
| transcribe.cpp, `whisper-small.en` Q8_0 | 477 MiB | 134 MiB | 331 MiB |

The columns are the kernel's `Rss`, `Pss_Anon` and `Pss_File` for the process. `Pss_File`
counts every mapped file, the runtime's libraries as well as the weights: about 75 MiB of it is
libraries for the engine and 18 to 25 MiB for the other two. Where this note says "private
memory" of a q figure it means the anonymous column; each runtime ran alone in its process, so
none of it was shared.

The engine memory-maps its weights. Anonymous memory is the process's own and cannot be given
back; file-backed pages are the model file in the page cache, which the OS reclaims under
pressure and shares between processes. For the same Parakeet v2, the engine's private memory is
a third of ONNX Runtime's. Both Windows machines agree: 382 against 1,168 MiB on beast, 387
against 913 on minibeast ([B], [M]).

**On Windows** ([B]). The installed Cadent 0.7.0 with Parakeet v2 on DirectML, sampled on two
days:

| | first run, up 7.7 hours | re-run, up 2.6 hours |
|---|---|---|
| Private bytes (committed) | **1,974 MiB** | 1,988 MiB |
| Working set | 146 MiB after Windows trimmed it; peak 1,140 MiB | 461 MiB |
| Idle CPU | 0.12% of one core | 0.06% |

The committed figure is the stable one; the working set is whatever Windows has left an idle
program at that moment. Private bytes include what the graphics driver commits, and a bare
script holding the same model on DirectML shows 2,015 MiB, so nearly all of it is the speech
runtime here too. A bare engine process commits 394 MiB with that model on the CPU and 1,141
to 1,194 MiB on Vulkan. Cadent on Windows with no model loaded was not measured.

**On macOS** ([A]). Cadent was not installed on the M1 Max, so these are bare runtime
processes, by the footprint Activity Monitor shows, after a 22 s dictation:

| | Process footprint | Held for the GPU, outside the process |
|---|---|---|
| ONNX Runtime, Parakeet v2 (today's recommended) | 1,401 MiB, and 2,497 after a 50 s clip | none |
| faster-whisper, `distil-small.en` (today's default) | 759 MiB | none |
| engine on Metal, Parakeet v2 Q4_K_M | **161 MiB** | about 615 MiB while in use |
| engine on Metal, 110M Parakeet | 126 MiB | about 290 MiB while in use |

Metal wires the weights for the GPU and charges them to no process, so the honest figure for
the default model in use is about 0.8 GiB, against 1.4 GiB or more today. ggml releases the
GPU's share by itself after a few idle minutes, leaving 116 MiB. The GPU column is a
system-wide difference read with other apps open, so it is approximate.

### Size (measured from the shipped macOS build)

`Cadent-0.7.0-arm64.dmg` is 114 MiB and unpacks to a 281 MiB app. By component, with a zlib
pass over each group as a guide to its share of the download:

| Component | Unpacked | Share | Compressed (zlib) |
|---|---|---|---|
| Qt and PySide6 | 78 MiB | 28% | about 27 MiB |
| ONNX Runtime and `onnx_asr` | 72 MiB | 26% | about 18 MiB |
| PyAV (FFmpeg, pulled in by faster-whisper; Cadent never decodes a file) | 48 MiB | 17% | 21 MiB |
| Python: interpreter, standard library, and the executable holding every pure-Python module | 26 MiB | 9% | about 18 MiB |
| `llama_cpp` (Metal build) | 17 MiB | 6% | 6 MiB |
| `tokenizers`, CTranslate2 and faster-whisper | 14 MiB | 5% | 4 MiB |
| numpy and pyobjc | 10 MiB | 3% | 3 MiB |
| Everything else (`hf_xet` 7 MiB, `rapidfuzz` 4 MiB, SQLite, icons) | 16 MiB | 6% | 6 MiB |

The speech runtimes are 134 MiB of the 281 (48%). Qt is 28%. Everything that is Python's own,
counting numpy and pyobjc, is 36 MiB (13%).

**On Windows the split is the same** ([B], on the installed 0.7.0 tree; [M] agrees from
0.6.0). 436 MiB installed, with LZMA per group summing to 110 MiB against a 107 MiB installer:

| Component | Unpacked | Share | LZMA |
|---|---|---|---|
| Qt and PySide6 | 93 MiB | 21% | 25 MiB |
| ONNX Runtime with DirectML, and `onnx_asr` | 70 MiB | 16% | 19 MiB |
| PyAV | 67 MiB | 15% | 19 MiB |
| CTranslate2, `tokenizers`, faster-whisper | 68 MiB | 15% | 13 MiB |
| `llama_cpp` (Vulkan) | 55 MiB | 13% | 7 MiB |
| Python: interpreter, standard library, `Cadent.exe` | 39 MiB | 9% | 18 MiB |
| numpy | 26 MiB | 6% | 5 MiB |
| Everything else | 19 MiB | 4% | 5 MiB |

The speech runtimes are 204 MiB (47%) and about 50 MiB of the download; Qt is 21% and 25 MiB;
Python with numpy 15% and 23 MiB.

### Start-up (measured, q; warm, from source)

From process spawn to the first turn of the Qt event loop: 0.76 to 0.97 s over four runs, of
which 0.63 to 0.84 s is Python imports and under 0.1 s is building the app. The disk cache was
warm and a compile was running on the box. A cold start of the frozen app on Windows or macOS,
which is what a user feels, has not been measured on any machine (§9). Model load is separate
and belongs to the speech runtime. On Windows it is 4.7 s for one DirectML session on beast
(6.6 to 7.0 s when Windows throttles the process; companion note §4) and
7.6 s for Cadent's probe-then-discard pair on minibeast; the engine loads Parakeet v2 and runs a
first clip in 0.4 to 0.7 s from a cold file, on CPU or Vulkan ([B], [M]). On the M1 Max it
takes 0.15 s on Metal, against 0.56 s for one ONNX Runtime session ([A]). Each GPU backend also
compiles shaders once, for 3 to 5 s (companion note §3).

### What the baseline says

| Criterion | Today | Largest lever | Second | Third |
|---|---|---|---|---|
| Memory, model loaded | 1,015 MiB on Linux; 1,974 MiB committed on Windows (Parakeet v2) | the speech runtime: about 730 MiB less anonymous memory, with the weights (about 500 MiB at Q4_K_M, 760 at Q8_0) in reclaimable file-backed pages instead | model choice: the 110M Parakeet holds 385 MiB | unloading an idle model: reload is under a second |
| Memory, idle | 105 MiB | Qt and the UI: 65 MiB | Python: up to 34 MiB | |
| Idle CPU | 0.06 to 0.2% | already low; nothing to win | | |
| Download | 114 MiB (macOS), 107 MiB (Windows) | the speech runtimes: about 43 and 50 MiB compressed | Qt: about 27 and 25 MiB | Python with numpy: about 21 and 23 MiB |
| Launch to ready | 0.8 s warm on q, cold unmeasured | Python imports: about 0.7 s | | |
| Model ready after launch | 5 s or more on DirectML | the speech runtime: under a second | | |

## 2. Routes to the engine

All four official bindings sit on one C header guarded by an ABI hash
([E `docs/bindings.md`](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/bindings.md)).
No route is second-class in what it can call.

| | Python | C++ | Rust |
|---|---|---|---|
| Binding | [`transcribe-cpp`](https://pypi.org/project/transcribe-cpp/) on PyPI, pure `ctypes` | None needed: `include/transcribe.h` is the API. No C++ wrapper classes are published | [`transcribe-cpp`](https://crates.io/crates/transcribe-cpp) (safe) over [`transcribe-cpp-sys`](https://crates.io/crates/transcribe-cpp-sys) |
| Maintainer | The engine's author, from the same tag | same | same; sole crate owner; 323,381 downloads |
| How the native code arrives | Prebuilt wheels per OS | Build with CMake ≥ 3.16 and C++17, or link the prebuilt `transcribe-native-<platform>.tar.gz` from GitHub Releases against the tagged header. No CMake package config is installed | A source build by default: the `-sys` crate carries the C++ tree and compiles it with the `cmake` crate ([E `Cargo.toml`](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/Cargo.toml)). `TRANSCRIBE_DIR` links a prebuilt install instead |
| Backends | Whatever the wheel carries | CMake options | Cargo features: `metal` (default), `vulkan`, `cuda`, `rocm`; `dynamic-backends` makes each a module loaded at run time, as in the wheels |
| Linux glibc floor | 2.27, from the wheel | the build machine's, unless the prebuilt bundle is used | same as C++ |

**A fourth route exists only in Rust: an engine with no C or C++ in it.**
`pure-rust-speech-engines.md` surveyed them on beast, and the companion note §7 reviews that
survey. The one that passes Cadent's accuracy gate on the model Cadent uses is
[`wavo`](https://crates.io/crates/wavo) 0.11.1 (MIT):

| | `transcribe-cpp` crate | `wavo` crate |
|---|---|---|
| What builds it | cargo, CMake and a C++ compiler; the Vulkan SDK's shader compiler for Vulkan | cargo alone; 38 s to under 3 minutes across the four machines |
| What it adds to a binary | 3.9 MiB for the CPU; its prebuilt Vulkan library is 41 MiB more | 7.5 MiB with Vulkan and DX12 |
| CPU code | chosen at build time for the Rust crate (AVX2 by default); per-chip modules in the prebuilt wheels | chosen at run time, so one binary serves old CPUs |
| Model files | GGUF, every quantisation; 16 model families | the same GGUF files at F32, F16 and Q8_0; not the 110M Parakeet |
| ggml in the process | yes, its own copy | none |
| Record | 203 days, 331,031 downloads, one maintainer | 80 days, 577 downloads, one main author |

This is something Python and C++ cannot offer, and it is a real point for Rust: a speech engine
that is an ordinary dependency, with no second toolchain in CI. It is not a reason to depend on
this one. Measured on beast, minibeast, agentx and q, `wavo` is faster where it has a kernel
written for the hardware (VNNI on x86, NVIDIA on Vulkan) and level or slower elsewhere, and it
holds about twice `transcribe.cpp`'s private memory on a CPU and five times on Metal. The
table and the decision are in the companion note §7.

In C++ and Rust, Cadent's CI compiles the engine and its Vulkan shaders on each OS or consumes
the release tarballs, and ADR 0011's `ubuntu-24.04` runner sets the glibc floor again.

## 3. The UI without Qt

The surface is small: a tray icon and menu, the overlay pill, settings, the first-run wizard,
the history window. Two of those are resident (tray, pill). Three are windows a user opens a
few times a month.

### What each way of drawing costs (measured, q, headless KWin Wayland session)

One process each, idle, after it settled. PSS is used where a build has several processes.

| What | Memory | Idle CPU | Notes |
|---|---|---|---|
| Rust, no toolkit: StatusNotifierItem tray over D-Bus (`ksni` 0.4.0) and an audio host (`cpal` 0.18.2) | **5.8 MiB RSS** | 0.0% | 4.9 MB binary. The resident job, minus the hotkey and the overlay |
| Python, no toolkit: Cadent's non-UI modules imported | 40 MiB RSS | n/a | From §1 |
| Python and PySide6: tray icon and one window | 54 MiB RSS | n/a | Qt Widgets draws in software |
| Python and GTK 4: one window, software renderer (`GSK_RENDERER=cairo`) | 65 MiB RSS | n/a | |
| Python and GTK 4: one window, default GPU renderer | 198 MiB RSS | n/a | The NVIDIA driver's libraries are most of it |
| `slint` 1.19.1: one window with a label and a button, **software renderer** (`SLINT_BACKEND=winit-software`) | **22 MiB RSS** (17 MiB PSS) | 0.0% | 28 MB binary, default features |
| The same `slint` window, FemtoVG renderer on OpenGL | 92 MiB RSS (61 MiB PSS) | 0.0% | |
| The same `slint` window, backend left to its default on this box | 152 MiB RSS (121 MiB PSS) | 0.0% | Not checked which backend it chose |
| `egui`/`eframe` 0.38.1: one window with a label and a button, default `wgpu` renderer | 162 MiB RSS (121 MiB PSS) | 0.2 to 0.4% | 29 MB binary. A GPU context, again |
| App A, shipped build: Tauri 2 on WebKitGTK, first-run window, no model | **325 to 345 MiB PSS** over three runs, five processes | 1.3 to 1.8% | Main process 131 MiB; two web content processes 65 and 102 MiB; network process 28 MiB |
| App B, shipped build: own GPU toolkit on `wgpu`, first-run window, no model | **219 MiB PSS**, one process | 24% with the window animating | Drew through Vulkan on the box's Quadro P400. Not an idle figure: the window could not be closed headlessly |
| Cadent today, idle, no model | 105 MiB RSS | 0.2% | From §1 |

Reading it:

- **The resident process should carry no toolkit.** Tray registration and audio in Rust cost
  under 6 MiB. Everything a toolkit adds sits on top of that for as long as it is loaded.
- **GPU drawing is the expensive choice, not the cheap one.** Every GPU-drawn option here
  (GTK 4's default renderer, `egui` on `wgpu`, `slint` on OpenGL, App B) costs 90 to 220 MiB
  for one window on a machine with a discrete GPU driver. The same `slint` window drawn in
  software costs 22 MiB. Qt Widgets and GTK with Cairo, also software, cost 50 to 65 MiB
  including Python.
- **A webview is the heaviest route measured, on Linux.** App A's web processes and network
  process alone hold about 195 MiB. Its AppImage is 339 MB unpacked, of which WebKitGTK,
  JavaScriptCore and ICU are 131 MB and the app's own binary 29 MB. The same AppImage forces
  `GDK_BACKEND=x11`, so on a Wayland desktop it runs through XWayland
  (`apprun-hooks/linuxdeploy-plugin-gtk.sh` L17 in the unpacked build).
- **On Windows and macOS the webview's memory is unmeasured.** The OS supplies WebView2 and
  WKWebView, which is why App A's installers are 16 MiB and 14 MiB. What those processes hold at
  idle needs a Windows box and `agentx` (§9).

### Which route can draw the pill and sit in the tray, on all three OSes

The settings window is the easy part. The tray and the click-through pill are where ADRs 0006
and 0014 spent their effort.

| | Tray | Click-through, always-on-top pill: Windows, macOS, X11 | Pill on Wayland |
|---|---|---|---|
| **OS APIs behind the platform seam** | `Shell_NotifyIcon`; `NSStatusItem` (a template image, ADR 0006); StatusNotifierItem over D-Bus, painting its own ink (ADR 0014) | A layered, no-activate, topmost window; a non-activating `NSPanel`; an override-redirect window with an empty input shape | `wlr-layer-shell` with an empty input region, on KWin and wlroots only. Mutter does not implement it (`linux-desktop-integration.md`) |
| **Any toolkit built on `winit`** (`egui`, `slint`, `iced`) | Not `winit`'s job. `tray-icon` 0.29.0 covers Windows, macOS and Linux (AppIndicator on GTK 3, or `ksni`); `slint` has its own `SystemTrayIcon` | Yes: transparent windows, a window level, `set_cursor_hittest(false)` | **No.** In `winit` 0.30.13 the window level is "Unsupported" on Wayland and `set_outer_position` is "Not possible on Wayland"; there is no layer-shell surface ([`window.rs`](https://github.com/rust-windowing/winit/blob/v0.30.13/src/window.rs), [`wayland/window/mod.rs` L273, L430](https://github.com/rust-windowing/winit/blob/v0.30.13/src/platform_impl/linux/wayland/window/mod.rs#L273)) |
| **Webview shell (Tauri)** | Its own tray plugin on the same `tray-icon` crate | Yes | App A adds `gtk-layer-shell` itself, and ships the overlay **off by default on Linux** because it can steal focus |
| **Qt today** | `QSystemTrayIcon` | Yes (`overlay.py`) | No overlay on the Wayland tiers (ADR 0014) |

Two things follow. No toolkit draws the pill on Wayland; whoever wants one writes the
layer-shell surface by hand, as App B does and as ADR 0014 names as future work, and GNOME gets
none either way. And on the other three targets the pill is one small window per OS that any
route can make, so it does not choose the toolkit. The tray is the same story: on Linux it is a
D-Bus object, and Cadent already paints its own mark there.

### The options, on the criteria

| Option | Resident cost | Cost while a window is open | Size it adds | Covers tray and pill? |
|---|---|---|---|---|
| **A. OS APIs for tray and pill; settings in a separate on-demand process** | about 6 MiB plus the pill window | whatever the settings toolkit costs, only while open | the settings toolkit, once | Yes, by hand per OS, which is what the adapters already are |
| **B. One native-drawn toolkit for everything, in the resident process** | the toolkit, always: 22 MiB for `slint` drawing in software, 92 to 162 MiB for anything on a GPU | same | small | Tray yes (`slint` has one); pill not on Wayland |
| **C. Webview shell** | about 195 MiB of web processes on Linux; unmeasured elsewhere | same | 131 MB on Linux; near zero on Windows and macOS | With extra work, and with App A's Wayland caveats |
| **D. Each OS's own widgets** (Win32 or WinUI, AppKit, GTK) | small | small on Windows and macOS (unmeasured); 65 to 198 MiB for GTK 4 | none on Windows and macOS | Yes |
| **E. Tray only; settings as a file or a local page in the user's browser** | about 6 MiB | none of Cadent's | none | Tray yes; the wizard's permission and microphone steps need a real window |

Option A is the leanest that keeps the whole interface, and the only one where the choice of
settings toolkit stops mattering for idle memory. Option B with a software renderer is the
simpler program (one process, one event loop) and costs about 16 MiB more while idle; it is the
fallback if the on-demand window proves awkward. Option D is three UIs to write and keep in
step. Option E is leaner still but gives up the first-run wizard, which is where permissions
are explained (ADR 0012).

For the on-demand window in option A, the sources separate the candidates only partly:

- A **webview** is ruled out on Linux by packaging, not taste. Cadent ships a tarball, an
  AppImage and an AUR package (ADR 0011); WebKitGTK is either a system dependency (q, an Arch
  box, does not have `webkit2gtk-4.1` installed) or 131 MB in the bundle.
- A **GPU-drawn toolkit** costs 90 to 160 MiB while the window is open, which is acceptable
  for a window that is rarely open and not for anything resident.
- A **software-drawn toolkit** is the fit, and `slint` is the one measured: 22 MiB, with
  accessibility and a tray element among its default features. `egui` ships with `wgpu` as its
  default renderer and was only measured that way. Whether a `slint` window reads well enough
  as Cadent's settings is a design question the numbers do not answer (§9).

## 4. What the apps already built on this engine do

Five were examined. The engine's Rust crate has five reverse dependencies on crates.io and
over a hundred `Cargo.toml` files on GitHub name it; none of the sizeable ones is C++.

| | A: the engine author's own dictation app | B: a second dictation app | C: a transcription app | D: a Linux-first dictation daemon | E: the coding-agent app that prompted this |
|---|---|---|---|---|---|
| Stars, licence | about 44,000, MIT | about 12,000, MIT | about 4,900, AGPL-3.0 | about 1,900, MIT | n/a |
| Language and UI | Rust, Tauri 2 webview, React | Rust, its own GPU UI toolkit | Rust, Tauri 2 webview, Svelte | Rust daemon and CLI; GTK 4 and `egui` indicators as separate binaries | TypeScript on Node, Electron |
| Engine | `transcribe-cpp = 0.6.0`, every model | `=0.6.0`, patched from a fork | 0.6.0 on main, unreleased | Whisper in-process through another crate; this engine in a separate worker binary | npm `transcribe-cpp` 0.6.0 |
| Engine in a child process? | **Yes**, the same executable relaunched as a worker | not checked | not checked | **Yes** | **Yes** |
| Hotkey | Its own hotkey crate on macOS and Windows; the Tauri shortcut plugin on Linux. **On Wayland the user binds a compositor shortcut to a CLI flag or `SIGUSR2`.** No portal | X11 key grabs; the **GlobalShortcuts portal** on Wayland, with compositor-specific fallbacks | The Tauri shortcut plugin; no Wayland path found | Compositor keybindings recommended; evdev fallback | n/a |
| Microphone | `cpal` fork, `rubato` | `cpal`, `rubato` | `cpal`, `rubato` | `cpal`, `rubato` | n/a |
| Text injection | Clipboard paste. `enigo` sends the chord; on Linux it first tries `wtype`, `dotool`, `ydotool` or `xdotool` as subprocesses | Clipboard paste. XTEST on X11; on Wayland `wtype` or the **RemoteDesktop portal with a restore token**, clipboard by data-control | `enigo`; the clipboard is never restored | A chain of `wtype`, libei, `dotool`, `ydotool`, then `wl-copy` | n/a |
| Tray and overlay | Tauri tray; overlay is a second webview, `NSPanel` on macOS, `gtk-layer-shell` on Linux, off by default there | **By hand per OS**: StatusNotifierItem on Linux, `NSStatusItem` on macOS; overlay as layer-shell on Wayland, override-redirect on X11, a non-activating panel on macOS, a topmost tool window on Windows | A transparent window; no tray found | `ksni` tray; two indicator binaries | n/a |
| Cleanup | **Remote HTTP only**, plus the OS vendor's on-device model on macOS. No llama.cpp | A small tagger model, not an LLM | A chat model on a configured server | An external command or an HTTP endpoint | n/a |
| History | `rusqlite` | JSON files | Markdown files | JSONL with an FTS5 index | n/a |
| Installers | Tauri bundler: NSIS, MSI, DMG, deb, rpm, AppImage; updater; signed and notarised | Own updater; deb, rpm, bare executable; signed and notarised | Tauri bundler | deb, rpm, AUR, Homebrew | n/a |
| Latest release sizes | Windows setup 16 MiB, DMG 14 MiB, deb 33 MiB, AppImage 107 MiB | Windows setup 35 MB, DMG 50 MB, deb 58 MB, bare Linux executable 144 MiB | predates the engine | 33 to 73 MB per binary | n/a |
| Memory on q, first-run window up (§3) | 325 to 345 MiB | 219 MiB | not run | not run | n/a |
| Rust lines | 38,625, plus 24,886 of TypeScript | 717,329 under `src/` | 23,214 | 313,708 | n/a |

The only C++ consumer found is a four-star Qt 6 Widgets app.

What this is evidence of:

- **Rust with this engine ships, at scale, on three OSes.** So does `cpal` for capture, a child
  process for the engine, and (App B) a tray and an overlay written against each OS by hand.
- **None of them is lean by Cadent's measure.** Both that were run hold two to three times
  Cadent's idle memory. They are small to download on Windows and macOS, and that is all.
- **Nobody runs a local LLM in the same binary.** Two projects that tried to link llama.cpp
  beside this engine backed out: one keeps its llama crate to macOS with the comment "Windows
  statically double-links ggml; Linux packaging breaks"; another compiles the engine against
  "the ggml that [its llama crate] already builds — never a second copy" and maintains that
  build itself. App D documents the same collision with whisper.cpp: both "vendor a copy of ggml
  exporting the same 644 global symbols, and the linker resolves each name once".
- **Wayland is where the native apps are weakest, and where Cadent has done the most.** App A
  has no portal path: hotkeys need a compositor binding or the `input` group, and paste needs
  `wtype` or `dotool` installed. Its tracker shows 14 open and 104 closed issues matching
  "wayland", and 17 open and 149 closed matching "paste". App B does what Cadent does
  (GlobalShortcuts portal, RemoteDesktop portal with a restore token, data-control clipboard),
  which shows the approach ports to Rust, and still has 53 open issues matching "wayland" and
  140 matching "paste". ADRs 0007, 0008, 0013 and 0014 are that ground already covered, with no
  evdev, no `input` group and no helper tools.

Sources, by app and commit:

- **A** at `cbde284e`: `src-tauri/Cargo.toml` L32, L56, L68, L80, L83–L89, L144–L190;
  `src-tauri/src/engine_supervisor/mod.rs` L1–L20; `src-tauri/src/settings.rs` L239–L258;
  `src-tauri/src/clipboard.rs` L74–L191; `src-tauri/src/overlay.rs`;
  `src-tauri/src/llm_client.rs`; `README.md` L200–L255; its hotkey crate's `README.md` L64–L85
  and L136–L143 at `ac7ffc34`; release `v0.10.3` (2026-12-07), whose AppImage was unpacked and
  run for §3.
- **B** at `149f83c4`: `Cargo.toml` L47–L62, L71, L106, L140–L154; `src/linux/portal.rs`
  L1–L13; `src/linux/remote_desktop.rs`; `src/linux/clipboard.rs`; `src/linux/tray.rs`;
  `src/macos_rune/status_item.rs`; `src/rune_hud.rs` L1–L7; release `v3.9.1` (2026-12-19),
  whose Linux executable was run for §3.
- **C** at `1960312c`, under `apps/whispering/`: `packages/transcription/Cargo.toml` L25;
  `src-tauri/src/paste.rs`, `shortcuts.rs`, `pill.rs`, `cleanup.rs`.
- **D** at `8f6c97b3`: `Cargo.toml` L100; `crates/gguf-worker/Cargo.toml` L1–L32;
  `src/hotkey/mod.rs`; `src/output/mod.rs`; `src/tray.rs`; `src/osd/mod.rs`.
- **E** at `033208fd`: `apps/server/package.json` L88, L97; `apps/server/src/speech/native.ts`;
  `dictation.raw.mjs`; `loadSpeech.raw.mjs`.
- The two ggml reports: `src-tauri/Cargo.toml` L153–L155 of a nine-star app at `f3cc7e3f`, and
  `crates/transcribe-cpp-sys/Cargo.toml` L7–L50 of a 544-star runtime at `d7c56347`.
- Issue counts: `gh api search/issues` for `repo:<app> is:issue is:<state> in:title,body
  <keyword>`, 2026-12-28. Keyword matches, not triaged counts.

The reads were done at the pinned commits by a delegated pass. The ones this note leans on (the
engine dependency, the worker process, App A's hotkey and paste paths, the release sizes, the
ggml reports) were re-read by hand.

## 5. The language, on the criteria

What each option would weigh is built from the measured parts in §1 and §3. Figures marked
"est." are sums of measured parts, not measurements of a finished program.

| | Python, Qt removed | Native core, thin Python shell | C++ | Rust |
|---|---|---|---|---|
| **Idle memory, no model** | 40 MiB plus tray and pill code (measured floor) | the same 40 MiB, plus the core's process | est. under 10 MiB | **5.8 MiB measured** for tray and audio; est. under 15 MiB with hotkey and pill |
| **Memory, model loaded** | set by the engine and the model, not the language: about 360 MiB private for Parakeet v2, about 140 for the 110M model, plus mapped weights | same | same | same |
| **Idle CPU** | 0.2% today | same | same | 0.0% measured for the floor |
| **Download, macOS** | est. 30 MiB: Python 18, numpy and pyobjc 3, engine 3, llama.cpp 6 | est. 30 MiB or more: the shell's Python stays | est. 12 to 15 MiB | est. 12 to 15 MiB: engine 3, llama.cpp 6, the app and a settings toolkit |
| **Download, Windows** | est. 50 MiB: Python and numpy 23, engine 18, llama.cpp 7 | est. 50 MiB or more | est. 30 MiB | est. 30 MiB: engine 18, llama.cpp 7, the app and a settings toolkit. Two Vulkan backends are most of it |
| **Launch to ready** | about 0.7 s of imports, less without Qt | same | a native start | a native start |
| **What it keeps** | The platform adapters, the pipeline, vocabulary, history, config, downloads and their tests: about 10,000 lines and most of the suite | The same, minus what moves into the core | Nothing as code | Nothing as code |
| **What it rewrites** | The UI (6,000 lines) with no toolkit Python supplies for it: tray and pill by hand through `ctypes`, `pyobjc` and D-Bus; a settings window in Tk or a webview binding | The UI, and a second toolchain and build per OS for the core | Everything | Everything |
| **What carries each part** | `pynput`, `sounddevice`, `jeepney`, the existing adapters | as left | OS APIs by hand; PortAudio; llama.cpp; no library found doing `pynput`'s job | `cpal`, `rusqlite`, `zbus` or `ashpd`, `wayland-client`, `x11rb`, `hf-hub`, `llama-cpp-2`; hotkey and injection by hand or from `enigo` and App A's hotkey crate |
| **Prior art on this engine** | The official binding; no shipped app found | none found | one four-star app | Apps A to D, and over a hundred smaller projects |
| **Build and release** | PyInstaller stays, with one new hook | PyInstaller and a native build | CMake; the engine built from source or from the release bundle | Cargo; the engine built by its `-sys` crate. One executable that is also its own worker |

Reading it:

- **The native core under a Python shell is the worst of both.** It pays for a second
  toolchain and removes nothing: the interpreter's 40 MiB and 18 MiB stay. The binding it would
  replace is a thin `ctypes` layer over the same shared library.
- **C++ and Rust weigh the same.** With the Qt UI no longer worth keeping, C++ has no advantage
  left to set against being first: every sizeable consumer of this engine is Rust, the crates
  for capture, D-Bus, Wayland, SQLite and downloads exist and are maintained (`cpal` 0.18.2, `zbus` 6.9.0, `ashpd` 0.14.3,
  `wayland-client` 0.31.15, `x11rb` 0.14.0, `rusqlite` 0.44.0, `hf-hub` 1.0.0, `llama-cpp-2`
  0.1.161), and App B shows the portal path written in it.
- **Python with Qt removed is cheaper to reach and stops about 34 MiB, 19 MiB and 0.7 s
  short.** It keeps 10,000 working lines and their tests. But it has to rebuild the UI anyway,
  and Python has nothing to rebuild it with that is lean: Tk, or a webview binding with the
  costs in §3. The tray and pill would be written by hand against the same OS APIs a Rust port
  uses, in a language with no types for them.
- **So the real choice is Rust or Python-without-Qt, and the numbers price it instead of
  deciding it.** If the bar is "use less than today", both clear it once the speech runtime is
  swapped. If the bar is "as lean as this can be", only Rust reaches it.

## 6. Workers, and cleanup without `llama-cpp-python`

**The engine still belongs in a worker process in a native host,** though the three benches
moved the reasons around.

- **Keeping ggml copies apart: required on Windows only.** There the engine and
  `llama-cpp-python` cannot share a process; whichever loads second breaks, because both ship
  DLLs of the same names ([B]). On macOS with both on Metal, and on Linux on the CPU, they share
  one without trouble ([A]; companion note §6). A static native build has the linker's version
  of the Windows problem instead (below), so in the lean design the two ggml users end up in
  different processes on every OS anyway.
- **Ending cleanly: new, from the Mac.** A process that exits with a Metal model still open
  aborts, in the engine or in llama.cpp, whether or not they share a process ([A]). Something
  has to close the model on every path out. A worker makes that one small program's job, and
  makes a mistake there the loss of a child process and not Cadent itself going down with a
  crash report. It does not make a worker necessary: an in-process host that always closes its
  models is also correct. It makes the worker the cheaper thing to get right.
- **Giving memory back: cheap enough to rely on, and less needed on a Mac.** A worker "lives
  exactly as long as that model, so unloading returns all of its CPU and GPU memory to the OS"
  (App A). Load plus a first run from a cold file is 0.4 to 0.7 s for Parakeet v2 on CPU and
  Vulkan, 0.15 s on Metal, and about 0.2 s or less for the 110M model ([B], [M], [A]). So the
  resident process can drop the model after a spell of disuse, fall back to under 15 MiB, and
  reload when the hotkey goes down, before the user has finished speaking. On a Mac ggml has
  already released the GPU's share by then, so unloading saves the worker's own 120 to 160 MiB.
  A slow disk is unmeasured.
- **Starting early.** Both GPU backends compile shaders once: Vulkan at the first run, Metal
  when the library initialises, about 5 s per app ([A]). In the Python binding that is inside
  `import transcribe_cpp`; in a native host it is the call that initialises the backends, and
  it happens before a model is named. Vulkan's cost comes later, at the first transcription.
  So starting the worker is not enough by itself: at launch, in the background, it initialises
  the backends, loads the model and runs one short buffer, which covers both, and none of it is
  on the path of a key press.
- **Windows throttles it, and the engine does not mind.** Windows lowers the power priority of
  background processes, and on beast that made ONNX Runtime and faster-whisper 2 to 7 times
  slower ([B]; companion note §4). A windowless worker is the kind of process it applies to.
  The engine's threads opt out and its times did not change, which was measured; that the same
  holds for a llama.cpp cleanup worker was not. Each worker should opt its process out when it
  starts, which is one call. Whether today's Cadent, a tray app, is throttled is not known.
- **Crash containment: weaker than it looked, not gone.** App A's own words: "A GPU driver
  fault, `GGML_ASSERT` abort, or hang then kills only the worker". The failures that could be
  provoked on beast did not need it: a GPU that cannot allocate raises an error from load or
  from `run()`, and the session carries on ([B]). A lost device or a driver reset was not
  provoked, and an abort in the resident process would take the hotkey and the tray with it.

**What the pure-Rust engine showed about this argument.** `wavo` has no ggml, and it shared a
process with llama.cpp on Windows and on macOS, both running at once, with
every output correct (`pure-rust-speech-engines.md` §3; [A]; [M]). So a worker is not something
speech needs in principle: it is something this engine needs on Windows, and something the plan
wants anyway. `wavo` is not in the plan (companion note §7), and the two findings from
measuring it that bear on the worker are these:

- **The exit-time abort is narrower than first reported.** [A] found that a process ends
  cleanly when the binding or the language closes the model on the way out, which Python's
  binding and Rust's ownership both do. The abort needs a model deliberately left open. What
  still aborts on a Mac is llama.cpp with cleanup loaded and not closed. So the rule "close,
  then exit" matters most for the cleanup worker.
- **A single process is not the lean arrangement.** One process holding a copied model is
  heavier than two holding a mapped one, and it gives nothing back while idle: 764 MiB after
  five idle minutes for `wavo` on Metal, against 116 for this engine ([A]).

The seam should still be written so that it does not care where the engine runs: load, warm
up, run, unload, across a pipe or in the same address space.

In Rust the worker is the same executable started with a flag, which is how App A does it; it
costs no second artifact.

**Cleanup has three routes once there is no `llama-cpp-python`,** and the two ggml copies
decide between them:

| Route | ggml | Cost | Precedent |
|---|---|---|---|
| **1. A second worker executable that links llama.cpp** (`llama-cpp-2` in Rust) | Two copies, in two processes; they never meet | A second binary in the bundle, because one binary cannot link both: Cargo features are package-wide and the linker resolves each ggml symbol once (App D) | App D's worker, for the same reason |
| **2. Upstream's prebuilt `llama-server` as a child process, over local HTTP** | Two copies, two processes | Nothing to build: llama.cpp publishes binaries per OS and backend (macOS arm64 17 MiB, Linux Vulkan 31 MiB as archives, [release `b13792`](https://github.com/ggml-org/llama.cpp/releases/tag/b13792)). A port and an HTTP client; less control over load and unload | One small app in the survey bundles it; `llama-runtime.md` named it as the fallback in July |
| **3. One ggml: build the engine against llama.cpp's** | One copy, one process if wanted | A patched build of a pre-1.0 engine against a ggml it was not pinned to, maintained by Cadent. Saves one Vulkan backend, 43 MB unpacked | One 544-star runtime does this and maintains it |

Route 1 or 2 is the lean-enough answer and neither needs the engine patched. Route 3 is the
only way to "one ggml in the process", and it buys 43 MB of disk on Windows and Linux for a
standing maintenance cost. In all three the cleanup model, like the speech model, lives only
while it is wanted, which is what `cleanup.py` already does with its load-on-toggle rule.

## 7. Measured here: the commands

All on q. Memory is read from `/proc/<pid>/smaps_rollup` (`Rss`, `Pss`, `Pss_Anon`, `Pss_File`),
summed over the process tree, every 10 to 30 s; CPU from `utime + stime` in `/proc/<pid>/stat`.

**Cadent itself** (§1), from the repository's own environment at `a78c197`, with a scratch data
directory so nothing of the user's is touched:

```sh
export XDG_DATA_HOME=/tmp/lean/xdg/data XDG_CACHE_HOME=/tmp/lean/xdg/cache QT_QPA_PLATFORM=offscreen
.venv/bin/python -c 'import cadent.platform as p; from cadent.platform import fallback
p.pin(fallback.create()); from cadent.__main__ import main; main()'
```

The three states are a first run; `"setup_complete": true` in the generated `config.json`; and
that plus `"stt_engine": "parakeet", "stt_model": "parakeet-tdt-0.6b-v2"`. The fallback adapter
is pinned because the Linux adapter needs a display. Start-up was timed by passing the spawn
time in the environment and printing from a zero-delay `QTimer` after `CadentApp()` returned.

**The import ladder** (§1): one interpreter importing `numpy`, `sounddevice`, then
`cadent.{config,audio,inject,hotkey,chord,vocabulary,snippets,history,pipeline,hardware,downloads,models,stt,cleanup,gpu_pack}`,
reading its own `smaps_rollup` between steps and asserting `PySide6` was not loaded.

**Runtimes and models** (§1): one process per row, four runs of `samples/jfk.wav`, four threads.

```python
t.Model(gguf, backend="cpu").session(n_threads=4).run(pcm)                       # transcribe.cpp 0.6.0
onnx_asr.load_model("nemo-parakeet-tdt-0.6b-v2", path=d, quantization="int8",
                    providers=["CPUExecutionProvider"], sess_options=so)         # onnxruntime 1.32.0
WhisperModel("distil-small.en", device="cpu", compute_type="int8", cpu_threads=4)  # faster-whisper
```

**The macOS bundle** (§1): `gh release download v0.7.0`, `7z x Cadent-0.7.0-arm64.dmg`, then a
walk of `Cadent.app/Contents` summing file sizes by top-level name and running `zlib` level 6
over each group. The 53 errors `7z` reports are the bundle's symlinks.

**Toolkit floors** (§3), inside a headless compositor:

```sh
dbus-run-session -- sh -c 'kwin_wayland --virtual --socket wl-lean --no-lockscreen &
  sleep 3; WAYLAND_DISPLAY=wl-lean "$@"' sh <program>
```

- PySide6 6.12.1: a `QApplication`, a `QSystemTrayIcon` with a menu and one `QWidget`.
- GTK 4.24 through the system's PyGObject: one `Gtk.ApplicationWindow` with a label.
- `egui`/`eframe` 0.38.1 and `slint` 1.19.1: `cargo new`, a heading, a label and a button,
  `cargo build --release`, default features. `slint`'s renderer was chosen at run time with
  `SLINT_BACKEND=winit-software` and `winit-femtovg`.
- The Rust floor: `ksni` 0.4.0 (`blocking`) registering a tray with a two-item menu, then
  `cpal::default_host().default_input_device()`, then sleep. The session had no
  StatusNotifierWatcher, so the item connected to the bus and was not displayed.

**The shipped apps** (§3): the release assets of Apps A and B for Linux x64, each run inside
`bwrap` with a throwaway home directory and no network (`--unshare-net`), in the same headless
session. App A's AppImage was unpacked with `--appimage-extract` and its GTK hook changed from
`GDK_BACKEND=x11` to `wayland`, since the session had no X server. App B was given `/dev` so it
could reach the GPU, and logged `wgpu Vulkan on Quadro P400`. Neither was given a model.

## 8. What a lean Cadent would be

**Language.** Rust. One executable that runs as the resident process, as the speech worker and
as the settings window, chosen by a flag; a second small executable for cleanup, or upstream's
`llama-server` (§6).

**UI.** Option A of §3. The resident process draws the tray and the pill through OS APIs behind
a platform seam of the same shape as today's. Settings, the wizard and history are one window in
a software-drawn toolkit, opened on demand in its own process and gone when closed.

**Speech.** `transcribe.cpp` as the only runtime, in a worker that starts at launch, opts out
of Windows' throttling, warms up once, unloads when idle and closes its model before it exits,
on Vulkan and Metal with the CPU beneath them. Two English rows, both Parakeet: v2
at Q4_K_M as the default, the 110M model as the fast row and as the default where the CPU is
slow and no GPU works (companion note §7). No CTranslate2, no ONNX Runtime, no PyAV, no CUDA
build and no GPU support pack. The engine sits behind a seam that does not assume ggml or a
worker, so that another engine reading the same file could sit behind it later; none does
now.

**Carries over unchanged** (behaviour and data, reimplemented against the same spec):

- The files: `config.json`, `vocabulary.json`, `snippets.json`, `history.db` and their formats,
  so an existing install upgrades in place.
- The hotkey grammar: `chord.py` is a pure state machine with its own tests, which port as a
  table.
- Injection policy and per-app overrides (`inject.py`), and every decision in ADRs 0001 to
  0014: type or paste per platform, one permission on macOS, the support tiers on Linux, portals
  and no evdev, app identity, the tray mark.
- Vocabulary correction (ratio and metaphone must agree, the same thresholds) and snippets.
- The cleanup prompts, the diff guard and the timeout rule.
- Everything downstream of "a directory of files": Inno Setup, the DMG, the tarball, AppImage
  and AUR package, both signing flows, the Store submission, the changelog fragments.

**Rebuilt.**

- The platform adapters, 5,236 lines, against the same eight seams. The ADRs are the
  specification; the 195 platform tests are the acceptance list, rewritten.
- The whole UI.
- Speech loading, the model ladder and downloads.
- The test suite and the build.

**Changes a user would notice.**

- The Whisper rows go, today's default among them. The 110M Parakeet that takes the place of
  `distil-small.en` is more accurate on Cadent's set (4.35% against 6.26%) and several times
  faster ([B]).
- DirectML and the GPU support pack go. Vulkan was 5 to 10 times faster than DirectML on both
  Windows GPUs measured and faster than CUDA on the RTX 4090 ([B], [M]), so on Windows this is
  a gain. Under Linux it is unmeasured.
- A Mac gets GPU speech. ADR 0003's single CPU rung gives way to Metal with the CPU beneath: on
  an M1 Max, 0.13 s against 0.29 s for today's Parakeet over Cadent's clips, and against 0.87 s
  for today's default ([A]).
- The first start after an install spends 3 to 5 s compiling GPU shaders, once. Started at
  launch, that hides behind the wizard and the model download.
- Accessibility has to be earned again. `a11y.py`, the high-contrast path and the theme rest on
  Qt today, and the replacement toolkit's support needs checking before it is chosen.

**Order.**

1. **Swap the speech runtime in today's app.** It is the largest lever on memory and on size,
   its accuracy gate has passed, and on the two Windows GPUs measured it is five to ten times
   faster than today's Parakeet on DirectML. Against today's default model on CUDA the gain is
   smaller: 0.054 s against 0.073 s on the RTX 4090. Other GPUs are unmeasured.
   It is not a small change: the engine has to run in a worker process, because it cannot share
   a Windows process with `llama-cpp-python`. That worker's protocol (load, warm up, run,
   unload) is the one the Rust program needs, so the design is not thrown away. If the rewrite
   never happens, this alone should take Cadent's anonymous memory with Parakeet v2 loaded from
   about 940 MiB to about 400 on Linux. The 940 is Cadent itself; the 400 is an estimate, the
   idle app's 48 MiB plus what the engine held in a process of its own, and has not been
   measured in the app.
2. **The prototype below.**
3. **Port the adapters one target at a time**, each against its ADRs: Windows, macOS, X11,
   then the Wayland portal tier.
4. **The settings window**, the wizard and history.
5. **The cleanup worker.**
6. **Packaging**, a beta beside the Python app, then retirement of the Python app.

The Python app keeps shipping until step 6.

**The first prototype, and what kills the plan.** A Rust resident process on Linux (X11 and
KDE Wayland), reading Cadent's existing `config.json`, that does the whole loop with no settings
UI: tray, hold-to-talk through XRecord and through the GlobalShortcuts portal, capture, the
engine in a worker, and injection as ADR 0007 has it (typing through XTEST on X11; paste through
data-control or the portals, with a restore token, on Wayland). Linux first because it is the
hardest platform layer, because App B shows each piece is possible, and because it is the OS
the baseline was taken on. It carries one speech engine, `transcribe.cpp` in a worker; the
pure-Rust engine it was once going to carry as well has been measured on four machines and
dropped (companion note §7). It proves the plan if all three
hold, and kills it if any fails:

- **Idle under 20 MiB** with the worker unloaded, measured as in §7. The Python-without-Qt
  floor is 40 MiB; a prototype that lands near it has not earned a rewrite.
- **Hotkey release to text no slower than today** on the same machine and model.
- **The portal path behaves as ADRs 0007 and 0008 say**, on KDE and GNOME, with no helper
  tools and no `input` group.

## 9. What is settled, and what is still unmeasured

"B", "M" and "A" are the three bench notes.

| # | Question | Status | Answer, or what is left |
|---|---|---|---|
| 1 | Cadent's memory and idle CPU on Windows and macOS | **Partly answered** (B, A) | Windows, Parakeet v2 loaded: 1,974 and 1,988 MiB committed on two days, 0.06 to 0.12% CPU. macOS: bare runtimes only (§1). Left: Windows with no model loaded (any Windows box); Cadent itself on a Mac (`agentx`, once it is installed there) |
| 2 | How the Windows installer divides | **Answered** (B, M) | Speech runtimes 47%, Qt 21%, Python with numpy 15%, llama.cpp 13% |
| 3 | Cold launch-to-ready of the frozen app | **Open** | One Windows box; `agentx`. After a reboot, time from launch to the tray icon, three times, then warm; beside App A and a trivial native tray program on the same machine |
| 4 | What a webview shell holds on Windows and macOS | **Open** | One Windows box; `agentx`. App A's release build idle in the tray, all its processes summed. Decides whether a webview is as heavy off Linux as on it |
| 5 | Which software-drawn toolkit for the settings window | **Open**; a design question | The General page in each candidate, by eye, by screen reader and by §7's memory sampler |
| 6 | Whether a Rust resident process stays under 20 MiB with a real hotkey hook and pill | **Open** | The prototype in §8: a Linux desktop with KDE and one with GNOME; q for the sampler |
| 7 | Whether idle-unloading the model is acceptable | **Answered on Windows and macOS** (B, M, A) | Yes: from a cold file, 0.4 to 0.7 s for Parakeet v2 on CPU and Vulkan and 0.15 s on Metal; about 0.2 s or less for the 110M model. Left: Linux, a slow disk |
| 8 | Whether the engine can share a Windows process with llama.cpp | **Answered: no** (B) | The worker is required for step 1 of §8 |
| 9 | Whether a pure-Rust engine should host speech | **Answered: not now** (`pure-rust-speech-engines.md`, A, M; q) | `wavo` on four machines: faster on a VNNI CPU and an NVIDIA GPU, slower on a Radeon, level on Metal, two to five times the memory. Dropped from the plan and the prototype; the seam stays neutral. The table is in the companion note §7 |

Question 5 was answered with `slint` (`settings-window-toolkit.md`), and the windows built on
it have since been opened on all three systems. On Linux, on q in a headless KWin session as
in §3, the real settings window is 25 to 27 MiB resident and 20 to 22 MiB proportional
against §3's 22 and 17 MiB for a label and a button, and the same build is an X11 client
where there is no Wayland (`rust/README.md`, the third and fourth Linux slices). The
tarball, AppImage and AUR-style package of ADR 0011 were built for the Rust app there too:
34.3, 47.4 and 46.5 MiB.

Also still unmeasured, and bearing on the plan: the engine on Vulkan under Linux, a mid-range
CPU with no GPU, on a Mac the shader cost in a real app bundle across an update, and on
Windows whether the system throttles Cadent itself. Those are
listed by machine at the end of the companion note.
