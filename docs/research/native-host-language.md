# Which language should host the speech engine: Python, C++ or Rust (research, 2026-12-28)

Companion to [`transcribe-cpp-engine.md`](transcribe-cpp-engine.md), which asks whether Cadent
should adopt `transcribe.cpp` at all. This note takes the next question: Cadent does not have
to stay Python, so which host language fits that engine best, and what would moving Cadent off
Python involve.

**Stack context.** Cadent 0.7.0 at `a78c197`: 16,054 lines of Python in 69 files under
`cadent/`, 15,271 lines of tests (1,230 test functions in 54 files, 13 of them
platform-specific), a Qt Widgets UI through PySide6, and a PyInstaller build per OS. Engine
facts are from tag [`v0.6.0`](https://github.com/handy-computer/transcribe.cpp/tree/v0.6.0) of
`handy-computer/transcribe.cpp`; links marked **E** are paths under it. Crate versions are from
the crates.io API on 2026-12-28.

**Naming and sources.** Other dictation apps are described, not named, as in
`vocab-biasing.md`. So that each claim about them can still be checked, §3 gives the commit and
file it was read from. Those reads were done at the pinned commits; the ones the recommendation
leans on (the engine dependency, the worker process, the hotkey and paste paths of the largest
app, the release sizes, the ggml collision reports) were re-read by hand.

## Verdict

**Stay on Python, and put the engine in a worker process.** A native rewrite is not needed to
reach anything the engine offers, the size it would save is mostly not Python's, and the part of
Cadent that is hardest to rebuild is the part the existing native apps do least well.

- The Python binding is `ctypes` over the same C ABI the Rust and Swift bindings wrap (§1).
  Every backend and feature is reachable from it; streaming, VAD and vocabulary were exercised
  from Python in the companion note.
- If Cadent ever did move, **Rust is where this engine is proven**: every sizeable app built on
  it is Rust. But Rust has no binding for Qt Widgets, so a Rust move is also a UI rewrite.
  **C++ keeps the UI** almost line for line and is unproven with this engine at any scale (§3).
- "One ggml in the process" is not something a native host gets for free. The engine and
  llama.cpp each vendor ggml; statically linking both fails, and the projects that tried say so
  (§3, §4).
- Two measurements would change this, and both are cheap: what Python actually costs in the
  bundle and at start-up (§6).

## 1. Routes to the engine

All four official bindings sit on one C header, guarded by an ABI hash: a binding refuses a
native library whose `header_hash` differs from the one it was generated against
([E `docs/bindings.md`](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/bindings.md)).
No route is a second-class citizen in what it can call.

| | Python | C++ | Rust |
|---|---|---|---|
| Binding | [`transcribe-cpp`](https://pypi.org/project/transcribe-cpp/) on PyPI, pure `ctypes`, `py3-none-any` | None needed: `include/transcribe.h` is the API. No C++ wrapper classes are published | [`transcribe-cpp`](https://crates.io/crates/transcribe-cpp) (safe) over [`transcribe-cpp-sys`](https://crates.io/crates/transcribe-cpp-sys) |
| Maintainer | The engine's author, released from the same tag | same | same; sole crate owner; 323,381 downloads |
| How the native code arrives | Prebuilt wheels per OS from PyPI (`transcribe-cpp-native`) | Build from source with CMake ≥ 3.16 and C++17 (`add_subdirectory`), or link the prebuilt `transcribe-native-<platform>.tar.gz` from GitHub Releases against the header from the tag. No CMake package config or `pkg-config` file is installed for `find_package`; non-CMake consumers get `lib/transcribe-link.json` | **A source build by default.** The `-sys` crate carries the whole C++ tree and compiles it with the `cmake` crate ([E `Cargo.toml`](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/Cargo.toml)). Setting `TRANSCRIBE_DIR` links a prebuilt install instead. No download-a-binary path |
| Backends | Whatever the wheel carries: Metal on macOS, Vulkan on Windows and Linux; CUDA as a second wheel | CMake options: `TRANSCRIBE_VULKAN`, `TRANSCRIBE_CUDA`, `TRANSCRIBE_HIP`; Metal on by default on Apple silicon | Cargo features: `metal` (default), `vulkan`, `cuda`, `rocm`; `dynamic-backends` makes each a loadable module chosen at run time, as in the wheels |
| Toolchain the build needs | none | a C++ compiler; for Vulkan the SDK and `glslc`; for CUDA the toolkit | the same C++ toolchain plus Rust ≥ 1.82. Vulkan shaders and CPU tiers make it a long build |
| Linux glibc floor | 2.27, from the wheel | whatever the build machine has, unless the prebuilt bundle is used | same as C++ |

Two consequences:

- **Python is the only route where someone else builds the binaries.** In C++ and Rust, Cadent's
  CI would compile the engine and its Vulkan shaders on each OS, or consume the release
  tarballs, which exist for the same platforms as the wheels.
- **The glibc floor becomes Cadent's again in a native build.** ADR 0011's `ubuntu-24.04`
  runner would set it, as it does now.

The TypeScript binding loads the same shared library through `koffi`
([E `package.json`](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/bindings/typescript/package.json)),
and there is a Swift package with an xcframework. Neither is a candidate host for Cadent.

## 2. What Cadent's Python does today, and what would carry it

"Mature" below means a maintained library that already does the job. "By hand" means writing
against the OS API directly, which is what Cadent's adapters mostly do already through `ctypes`,
`pyobjc` and a hand-written Wayland client.

| Part (lines today) | Python today | C++ | Rust |
|---|---|---|---|
| **UI**: tray, overlay pill, settings, wizard, history, theme (about 6,000) | PySide6, **Qt Widgets only**: `QtCore`, `QtGui`, `QtWidgets`, no QML | **Qt 6 Widgets, the same classes.** A translation, not a redesign. Mature | **No mature equivalent.** CXX-Qt lists QWidgets support as "limited" and says it does "not provide Rust bindings for QWidgets APIs" ([README at `9cfa8ab`](https://github.com/KDAB/cxx-qt/blob/9cfa8abe334561bfaa14a547a0f51f4a9f31a841/README.md)). The options are a rewrite in a webview (`tauri` 2.13.1), `slint` 1.19.1 or a GPU toolkit, or keeping the UI in C++ with a Rust core behind it |
| **Global hotkey** (`hotkey.py`, `chord.py`: 454, plus adapters) | `pynput` (low-level hook on Windows, event tap on macOS, XRecord on X11); the GlobalShortcuts portal through `jeepney` on Wayland | By hand per OS: `SetWindowsHookEx`, `CGEventTap`, XRecord, D-Bus. No C++ equivalent of `pynput` was found in use by any app in §3 | Partly mature. `global-hotkey` 0.11.0 covers Windows, macOS and "Linux (X11 Only)" ([README](https://github.com/tauri-apps/global-hotkey#readme)). The largest app uses its own `handy-keys` 0.3.6 on macOS and Windows (on Linux that crate reads evdev and has no portal). The portal is `ashpd` 0.14.3 or `zbus` 6.9.0 directly |
| **Microphone** (`audio.py`: 158) | `sounddevice` on PortAudio, 16 kHz mono float32 | PortAudio directly (it is a C library, and the Linux build already stages it), or Qt Multimedia. Mature | `cpal` 0.18.2, used by all four apps in §3, with `rubato` to resample. Mature |
| **Text injection and clipboard** (`inject.py`: 231, plus adapters) | `SendInput` and the Win32 clipboard by `ctypes`; `CGEventPost` and `NSPasteboard` by `pyobjc`; XTEST by `python-xlib`; on Wayland a hand-written client for `zwp_virtual_keyboard_v1` and the data-control protocols, else the RemoteDesktop and Clipboard portals | By hand, in the APIs' own language: Win32, CoreGraphics and AppKit (Objective-C++), libX11 with XTest, `libwayland-client` with generated protocol code, a D-Bus library | Partly mature. `enigo` 0.6.1 sends keys on Windows, macOS and X11, and lists its Wayland and libei backends as experimental ([README](https://github.com/enigo-rs/enigo#readme)); `arboard` 3.7.0 handles the clipboard. On Wayland the apps in §3 either shell out to `wtype`/`dotool`/`ydotool` or write the portal and data-control paths themselves over `zbus` and `wayland-client` 0.31.15 |
| **Platform seam** (`cadent/platform/`: 5,236, eight adapters, 34 capability fields) | One factory, no OS branches elsewhere (ADR 0005); never imports Qt (ADR 0013) | Rewritten. The design carries over; the code does not | Rewritten, likewise |
| **Cleanup LLM** (`cleanup.py`: 346) | `llama-cpp-python`: Vulkan wheel on Windows and Linux, Metal source build on macOS | llama.cpp itself. Mature, and upstream | `llama-cpp-2` 0.1.161 (2026-11-03, 2.6 million downloads). Maintained. None of the apps in §3 uses it; see §4 on ggml |
| **Vocabulary correction and snippets** (`vocabulary.py`: 191, `snippets.py`: 82) | `rapidfuzz` ratio and `jellyfish` metaphone, both must agree | [`rapidfuzz-cpp`](https://github.com/rapidfuzz/rapidfuzz-cpp) (MIT, active). Metaphone by hand or from a small library | `rapidfuzz` 0.5.0 (last release 2023-12) and `jellyfish` 1.0.0 (2023-06, under 10,000 downloads). Usable, quiet |
| **History** (`history.py`: 89) | stdlib `sqlite3`, one table, `LIKE` search | SQLite's C API or QtSql. Mature | `rusqlite` 0.44.0, bundled SQLite. Mature |
| **Config, JSON stores, downloads, hardware probes, GPU pack** (about 1,400) | `platformdirs`, stdlib `json`, `huggingface_hub`, `psutil`, `ctypes` probes of `nvcuda`/`libcuda` and Direct3D 12, `zipfile` over PyPI wheels | Qt's JSON and network classes, or libcurl; probes by hand as now; a zip library for the pack | `serde_json`, `hf-hub` 1.0.0, `zip`; probes by hand |
| **Packaging** (`packaging/`, `scripts/`, nine workflows) | PyInstaller onedir with four custom hooks; Inno Setup; DMG; tarball, AppImage and AUR; signing and notarisation; Store submission | CMake with `windeployqt` and `macdeployqt`. Everything after "a directory of files" survives: Inno Setup, DMG, AppImage, AUR, both signing flows, the Store scripts | The same survives if Qt stays. With a webview UI the Tauri bundler replaces Inno Setup and the DMG script and adds an updater, which Cadent has deliberately not had (ADR 0011) |
| **Tests** (15,271) | `pytest`, with fakes behind the platform seam | Rewritten | Rewritten |

Reading the table:

- **Mature in both:** audio capture, SQLite, the LLM runtime, downloads, fuzzy matching.
- **Mature in C++ only:** the UI, because it is already Qt Widgets.
- **By hand in both:** hotkey capture and text injection on every OS. This is the bulk of
  `cadent/platform/`, and it is by hand in Python too. A port translates `ctypes` and `pyobjc`
  calls into direct ones, which is easier to write and has to be proven again on every desktop.
- **Would shrink whatever the language:** the GPU pack and half the hardware probes exist for
  CTranslate2 and ONNX Runtime. If the engine replaced those runtimes they go, in Python as
  much as anywhere (companion note §7).

## 3. What the apps already built on this engine do

Five were examined. The engine's Rust crate has five reverse dependencies on crates.io and
over a hundred `Cargo.toml` files on GitHub name it; none of the sizeable ones is C++.

| | A: the engine author's own dictation app | B: a second dictation app | C: a transcription app | D: a Linux-first dictation daemon | E: the coding-agent app that prompted this |
|---|---|---|---|---|---|
| Stars, licence | about 44,000, MIT | about 12,000, MIT | about 4,900, AGPL-3.0 | about 1,900, MIT | n/a |
| Language and UI | Rust, Tauri 2 webview, React | Rust, its own GPU UI toolkit, no webview | Rust, Tauri 2 webview, Svelte | Rust daemon and CLI; GTK4 and egui indicators | TypeScript on Node, Electron |
| Engine | `transcribe-cpp = 0.6.0`, every model | `=0.6.0`, patched from a fork | 0.6.0 on main, unreleased; the shipped version used ONNX Runtime and whisper.cpp bindings | Whisper in-process through another crate; this engine in a separate worker binary | npm `transcribe-cpp` 0.6.0 |
| Engine in a child process? | **Yes**, the same executable relaunched as a worker | not checked | not checked | **Yes**, for a different reason (§4) | **Yes** |
| Hotkey | Its own hotkey crate on macOS and Windows; the Tauri shortcut plugin by default on Linux. **On Wayland the user binds a compositor shortcut to a CLI flag or `SIGUSR2`.** No portal | X11 key grabs; the **GlobalShortcuts portal** on Wayland, with compositor-specific fallbacks | The Tauri shortcut plugin; no Wayland path found | Compositor keybindings recommended; evdev fallback | n/a (in-app) |
| Microphone | `cpal` fork, `rubato` | `cpal`, `rubato` | `cpal`, `rubato` | `cpal`, `rubato` | n/a |
| Text injection | Clipboard paste. `enigo` sends the chord; on Linux it first tries `wtype`, `dotool`, `ydotool` or `xdotool` as subprocesses | Clipboard paste. XTEST on X11; on Wayland `wtype` or the **RemoteDesktop portal with a restore token**, clipboard by data-control | `enigo`; the clipboard is never restored | A chain of `wtype`, libei, `dotool`, `ydotool`, then `wl-copy` | n/a |
| Overlay | A second webview window; `NSPanel` on macOS, `gtk-layer-shell` on Linux, **off by default on Linux because it can steal focus** | A layer-shell overlay on Wayland | A transparent window | Two separate indicator binaries | n/a |
| Cleanup | **Remote HTTP only**, plus the OS vendor's on-device model on macOS. No llama.cpp | A small tagger model, not an LLM. No llama.cpp | A chat model on a configured server | An external command or an HTTP endpoint | n/a |
| Vocabulary | Engine `vocabulary` where the model supports it, else Levenshtein and Soundex | Engine biasing, prompt, and post-correction | A dictionary file | Post-correction | Engine `vocabulary` |
| History | `rusqlite` | JSON files | Markdown files | JSONL with an FTS5 index | n/a |
| Installers | Tauri bundler: NSIS, MSI, DMG, deb, rpm, AppImage; updater; signed and notarised | Own updater; deb, rpm, bare executable; signed and notarised | Tauri bundler | deb, rpm, AUR, Homebrew | n/a |
| Latest release sizes | Windows setup 16 MiB, DMG 14 MiB, deb 33 MiB, **AppImage 107 MiB** | Windows setup 35 MB, DMG 50 MB, deb 58 MB | predates the engine | 33 to 73 MB per binary | n/a |
| Rust lines | 38,625, plus 24,886 of TypeScript | 717,329 under `src/` | 23,214 | 313,708 | n/a |

The only C++ consumer found is a four-star Qt 6 Widgets app. It loads the engine as a shared
library at run time and keeps llama.cpp in its own shared library with ggml linked statically
inside, which is the Linux arrangement the companion note measured working.

What this is evidence of:

- **Rust plus this engine ships, at scale, on three OSes.** That is proven. So is `cpal` for
  capture and a child process for the engine.
- **Nobody in this set runs a local LLM in the same binary.** Cadent's in-process llama.cpp
  cleanup has no precedent among them. The two projects that tried to link both report the
  problem directly: one keeps its llama.cpp crate to macOS with the comment "Windows statically
  double-links ggml; Linux packaging breaks"; another avoids two copies by compiling the engine
  against "the ggml that [its llama crate] already builds — never a second copy", and maintains
  that build itself. App D documents the same collision with
  whisper.cpp: both "vendor a copy of ggml exporting the same 644 global symbols, and the linker
  resolves each name once", which is why its engine lives in a separate binary.
- **Wayland is where the native apps are weakest, and it is where Cadent has done the most.**
  App A, by far the largest, has no portal path: hotkeys need a compositor binding or membership
  of the `input` group, and paste needs `wtype` or `dotool` installed. Its tracker shows 14 open
  and 104 closed issues matching "wayland", and 17 open and 149 closed matching "paste". App B
  does what Cadent does (GlobalShortcuts portal, RemoteDesktop portal with a restore token,
  data-control clipboard) and still has 53 open issues matching "wayland" and 140 matching
  "paste". Cadent's ADRs 0007, 0008, 0013 and 0014 are the same ground, already covered, with
  no evdev, no `input` group and no helper tools.
- **Small installers come from the webview, not from Rust.** App A is 16 MiB on Windows, where
  the OS supplies the webview, and 107 MiB as an AppImage, where it has to bring one. App B, which
  draws its own UI, is 35 to 58 MB. Neither bundles an LLM runtime.

Sources, by app and commit:

- **A** at `cbde284e`: `src-tauri/Cargo.toml` L32, L56, L68, L80, L83–L89, L144–L190;
  `src-tauri/src/engine_supervisor/mod.rs` L1–L20; `src-tauri/src/settings.rs` L239–L258;
  `src-tauri/src/clipboard.rs` L74–L191; `src-tauri/src/overlay.rs`;
  `src-tauri/src/llm_client.rs`; `README.md` L200–L255;
  its hotkey crate's `README.md` L64–L85 and L136–L143 at `ac7ffc34`; release `v0.10.3`
  (2026-12-07).
- **B** at `149f83c4`: `Cargo.toml` L47–L62, L71, L106, L140–L154; `src/linux/portal.rs`
  L1–L13; `src/linux/remote_desktop.rs`; `src/linux/clipboard.rs`; `src/rune_hud.rs`;
  release `v3.9.1` (2026-12-19).
- **C** at `1960312c`, under `apps/whispering/`: `packages/transcription/Cargo.toml` L25;
  `src-tauri/src/paste.rs`, `shortcuts.rs`, `pill.rs`, `cleanup.rs`.
- **D** at `8f6c97b3`: `Cargo.toml` L100; `crates/gguf-worker/Cargo.toml` L1–L32;
  `src/hotkey/mod.rs`; `src/output/mod.rs`.
- **E** at `033208fd`: `apps/server/package.json` L88, L97; `apps/server/src/speech/native.ts`;
  `dictation.raw.mjs`; `loadSpeech.raw.mjs`.
- The two ggml reports: `src-tauri/Cargo.toml` L153–L155 of a nine-star app at `f3cc7e3f`, and
  `crates/transcribe-cpp-sys/Cargo.toml` L7–L50 of a 544-star runtime at `d7c56347`.
- Issue counts: `gh api search/issues` for `repo:<app> is:issue is:<state> in:title,body
  <keyword>`, 2026-12-28. Keyword matches, not triaged counts.

## 4. Weighing it both ways

### What a native Cadent would gain

| Gain | How much, on the evidence |
|---|---|
| **Bundle size** | Cadent's v0.7.0 installer is 106 MiB and its DMG 114 MiB. But the Python share of that is unmeasured, and most of the rest is not Python's: Qt stays in a C++ port, and CTranslate2, ONNX Runtime and PyAV leave with an engine replacement in any language (92 MB, 73 to 335 MB and 107 MB installed on Linux; companion note §6). The apps that are small got there with a system webview and no local LLM |
| **Start-up** | Unmeasured. PyInstaller onedir has no per-launch extraction (`packaging/cadent.spec`), so the cost is interpreter start plus imports, and speech and cleanup already load on background threads |
| **One ggml in the process** | **Not automatic.** A static native binary linking both the engine and llama.cpp hits the duplicate-symbol problem above. The ways through are a child process, separate shared libraries (which is what Python does today, and what was measured working on Linux), or building the engine against llama.cpp's ggml and carrying that patch. Native code makes the third option possible; it does not make it free |
| **No PyInstaller hooks** | Real but small: four hooks of under twenty lines each, plus `scripts/build.py`'s load-bearing-file check. Qt deployment tools and a Rust or CMake build of the engine with Vulkan shaders take their place |
| **The engine's streaming and GPU paths first-hand** | Nothing. The Python binding exposes every generic field, by policy ("an application must not need private binding internals to set a public generic option", [E `docs/bindings.md`](https://github.com/handy-computer/transcribe.cpp/blob/v0.6.0/docs/bindings.md)), and streaming, VAD and vocabulary were exercised from Python in the companion note |
| **A Wayland overlay** | Possibly, in C++ only. ADR 0014 ships no overlay on the Wayland tiers partly because "PySide6 exposes no `wl_surface`". C++ Qt can reach the native surface. That is one feature, and App A's experience is that a layer-shell overlay steals focus on some compositors |
| **Memory** | Unmeasured |

### What it would cost

- **The platform adapters and their ADRs.** 5,236 lines and fourteen ADRs record behaviour that
  was found by breaking things: the 80 ms injection gate that tells XTEST events from real ones
  (ADR 0007), `RequestClipboard` before `Start`, the restore token, the event tap that goes deaf
  (ADR 0002), UIPI silently dropping input into elevated windows, the dummy key that stops the
  Start menu opening, clipboard restore keyed on the sequence number. The ADRs carry the
  *decisions* across. The 195 platform-specific tests that pin the behaviour do not carry at
  all, and neither does the confidence.
- **The test suite.** 1,230 test functions, rewritten, in a language where faking the platform
  seam is more work than it is with `pytest`.
- **Release tooling.** Nine workflows, two signing flows, the Store submission, the changelog
  machinery in `scripts/release.py`. Most of it wraps a built directory and survives; the build
  step in front of it is new on each OS.
- **Time with no user-visible change.** App A is 38,625 lines of Rust plus 24,886 of TypeScript
  for a product without local cleanup, per-app overrides or a portal path.
- **For Rust specifically, the UI.** About 6,000 lines of Qt Widgets, including a theme system,
  high-contrast handling and accessibility work, rebuilt in a different toolkit.
- **For C++ specifically, being first.** No sizeable app hosts this engine from C++, so the
  build, the backend-module loading and the packaging would be Cadent's to work out, against a
  pre-1.0 header that has broken twice.

### The incremental paths

| Path | What it buys | What it costs |
|---|---|---|
| **A. Python app, engine in a Python worker process** | Crash isolation, as Apps A and E do it; settles the Windows ggml question whatever the answer; a clean unload that returns GPU memory | A small IPC protocol; audio copied across a pipe (a 30 s clip is 1.9 MB of float32) |
| **B. Python app, native core as a separate executable** (speech, and perhaps cleanup, in a Rust or C++ sidecar) | The same isolation; in principle one ggml for both, if the sidecar is built that way | A second toolchain and a second build per OS in CI, and it removes nothing from the bundle while Python and Qt remain. The binding it replaces is a thin `ctypes` layer over the same library |
| **C. Python app, native core as an extension module** | Nothing A does not, and it gives up the isolation | The build cost of B |
| **D. C++ app with the Qt UI kept** | The only full move that keeps the UI | Everything in "what it would cost" except the UI |
| **E. Rust app** | The proven host for this engine; the richest ecosystem for the parts in §2 | Everything, including the UI |

Path A is the only one that does not need a second language. It is also what the engine's
largest users converged on for reasons that have nothing to do with language.

## 5. Recommendation

**Stay Python; host the engine through the official binding; run it in a worker process
(path A).** The evidence it rests on:

1. Reach. The binding is first-party, released from the same tag as the engine, and exposes the
   whole generic API (§1). Nothing in the companion note's findings was out of Python's reach.
2. Size. The saving a rewrite is usually justified by is mostly the runtimes' and Qt's, not
   Python's, and the small native apps are small because of a system webview and the absence of
   a local LLM (§3, §4).
3. ggml. The one structural gain offered for a native host does not arrive by itself, and the
   two projects that tried in-binary coexistence backed out of it (§3).
4. Risk. The costliest thing to rebuild is the platform layer, and the native apps on this
   engine show how much of it is still unsolved in their own ecosystems (§3).

If the two experiments below come back badly for Python, the choice between the native options
is forced by the UI: **C++ with Qt** if the existing interface is to be kept, **Rust** if it is
to be rebuilt anyway. Rust is the better-trodden road for this engine; C++ is the shorter one
from where Cadent stands.

## 6. What the sources cannot settle

| # | Question | Machine | Smallest experiment |
|---|---|---|---|
| 1 | How much of the installer is Python, how much Qt, how much the speech runtimes? | Any machine with a build; a CI artifact will do | `du` over `dist/Cadent` grouped into: `python3*.dll` or the framework, `base_library.zip` and pure-Python packages; `PySide6`; `ctranslate2`, `onnxruntime`, `av`, `tokenizers`; `llama_cpp`. Then LZMA each group, as `parakeet-runtime.md` §3 did. If Python's own share is under about 15 MiB compressed, size is not a reason to move |
| 2 | How long from launch to a responsive tray, and where does it go? | `agentx` and one Windows box | Time the frozen app cold and warm to the first tray paint, then run `python -X importtime -m cadent` to attribute it. Compare against the time-to-ready of a trivial Qt Widgets C++ app on the same machine as the floor a C++ port could reach |
| 3 | Can a worker process be made invisible in latency? | q is enough | Path A as a 100-line spike: spawn a worker, send a 10 s and a 30 s float32 buffer over a pipe, return text. Report the added milliseconds against an in-process call. Apps A and E say it is negligible; neither publishes a number |
| 4 | Does the engine share a Windows process with `llama-cpp-python`? | `beast` if it runs Windows, otherwise any Windows box | Companion note §9, question 4. A pass makes the worker optional; a failure makes it mandatory, in Python or in any statically linked native host |
| 5 | Is a C++ host of this engine workable, given nobody has shipped one at scale? | q is enough (CPU) | A 50-line C program against the `transcribe-native-0.6.0-linux-x86_64-cpu-vulkan.tar.gz` bundle and the tagged header: `transcribe_init_backends(dir)`, load a GGUF, run a clip. Then the same with `add_subdirectory` and `-DTRANSCRIBE_VULKAN=ON`, timing the build. Only worth running if questions 1 and 2 argue for a move |
| 6 | Would a Rust UI be acceptable? | none; a design question | Not an experiment. The overlay pill and the settings window in the candidate toolkit, compared with the current ones, before any other Rust work |
