# Cadent's resident process in Rust: a Linux prototype

The first prototype named in `docs/research/native-host-language.md` §8. It does the whole
dictation loop on Linux with no settings UI, reading today's `config.json`. It is not shipped,
not packaged and not built in CI. The Python app is untouched.

## Before a beta

What is left before this can be offered beside the Python app. The behaviour-by-behaviour
audit is `docs/research/rust-parity.md`. On Windows nothing is left that code can finish.
The macOS and Linux lines are those threads' own; their columns of the parity document
say where each stands.

**Mike's word**

- A version, and a tag that cannot be mistaken for the Python app's `v*`.
- The merge, and any release.

**Mike's hand, on Windows**

1. Run `Cadent-Rust-Preview-Setup-<version>.exe` on a PC or VM. Dictate. Install it again
   over itself. Uninstall it once keeping the data and once deleting it. On a machine
   where Cadent has been used, its first start should say "your settings came with you",
   open no wizard, and leave Cadent's own folder and its start at login as they were.
2. With it installed, switch cleanup on: a notification should appear, filed under
   "Cadent (Rust preview)" in Settings, Notifications. Click one that says a rule was
   learned; Settings should open on that rule.
3. Start it on a PC or VM that has no graphics driver. It should dictate, on the
   processor.
4. Switch on a contrast theme, then open Settings: the system's colours, and the Theme
   row says why.
5. Change Settings, Accessibility, Text size, then open Settings: the text follows.
6. Start Narrator and use the wizard and Settings: each control is named, and a page
   turning, an undo and a download are spoken.
7. Sign the installer.
8. In Settings, Privacy & security, Microphone, switch "Let desktop apps access your
   microphone" off, and dictate. The pill should fail and a notice should say why: either
   that the microphone could not be opened, or that it gave only silence. Which of the
   two Windows does is not known, and both are handled. Switch it back on.

**Mike's hand, on macOS and Linux**

- macOS: the steps under "By hand, on the Mac".
- Linux: the list for seven at the end of the Linux sections.

## What is here

Two executables from one crate:

- **`cadent`**, the resident process: tray, hotkey, microphone, injection. No speech runtime
  and no UI toolkit is linked into it.
- **`cadent-speech`**, the speech worker (`--worker`) and the bench (`bench`). It is the only
  executable that links `transcribe.cpp`.

| Part | How | File |
|---|---|---|
| Tray | StatusNotifierItem over D-Bus (`ksni`), painting Cadent's own mark | `src/tray.rs` |
| Hotkey, X11 | XRecord tap (`x11rb`), every key, sided modifiers | `src/platform/x11.rs` |
| Hotkey, Wayland | GlobalShortcuts portal (`zbus`), `Activated` and `Deactivated` | `src/platform/portal_input.rs` |
| Chord grammar | `chord.py` ported as a state machine with a table of cases | `src/chord.rs`, `src/keys.rs` |
| Capture | `cpal` on ALSA, opened on press and closed on release | `src/audio.rs` |
| Speech seam | `SpeechEngine`: prepare, transcribe, release, landed | `src/speech/mod.rs` |
| Worker | load, warm up, run, unload over a pipe; exits to unload | `src/speech/{protocol,worker,session}.rs` |
| Runtime | `transcribe-cpp` 0.6.0; the only file that names it | `src/speech/runtime.rs` |
| Injection policy | `inject.py` ported: rungs, overrides, restore, last resort | `src/inject.rs` |
| Typing, X11 | XTEST, with a scratch keycode for characters the layout lacks | `src/platform/x11.rs` |
| Paste, X11 | CLIPBOARD selection ownership, XFixes counter | `src/platform/x11.rs` |
| Paste, Wayland | `ext-data-control-v1` or `zwlr_data_control_v1`; else the Clipboard portal | `src/platform/datacontrol.rs`, `portal_input.rs` |
| Paste chord, Wayland | RemoteDesktop portal keysyms, with a restore token in `portal-tokens.json` | `src/platform/portal_input.rs` |
| Pill | X11 only: an override-redirect bar with an empty input shape | `src/platform/x11.rs` |

The seam does not assume ggml or a worker. `InProcessEngine` hosts the same runtime behind the
same trait in the caller's process; `cadent-speech bench --in-process` runs it.

## Build

Needs Rust 1.82 or later, CMake, a C++ compiler, `glslc`, ALSA headers, and the Vulkan and
SPIR-V headers.

```sh
cd rust
cargo build --release          # Vulkan and CPU
cargo build --release --no-default-features   # CPU only
cargo test --release
```

Where the Vulkan headers are not installed (they were not on the test machine), install
`Vulkan-Headers` and `SPIRV-Headers` to a prefix in the home directory and point the build at
it:

```sh
export CMAKE_PREFIX_PATH=$PREFIX CXXFLAGS=-I$PREFIX/include CFLAGS=-I$PREFIX/include
export TRANSCRIBE_CMAKE_ARGS=-DVulkan_INCLUDE_DIR=$PREFIX/include
```

## Run

The prototype has no downloader. Put the model files in `$XDG_DATA_HOME/Cadent/models/transcribe-cpp/`:

```sh
curl -LO https://huggingface.co/handy-computer/parakeet-tdt-0.6b-v2-gguf/resolve/58239cf6d0ecb0af921e7936c1e5e0a8dba91dbb/parakeet-tdt-0.6b-v2-Q4_K_M.gguf
curl -LO https://huggingface.co/handy-computer/parakeet-tdt_ctc-110m-gguf/resolve/1c3f0d5378fdd358905cc410a93ed9e64f52d170/parakeet-tdt_ctc-110m-Q8_0.gguf
```

Then run `target/release/cadent` with `cadent-speech` beside it. Use a scratch
`XDG_DATA_HOME` to keep it away from an installed Cadent's data.

`config.json` keys it reads: `hotkey`, `hotkey_mode`, `min_hold_ms`, `paused`, `input_device`,
`max_utterance_seconds`, `stt_model`, `stt_device`, `injection_method`, `app_overrides`. Today's
speech rows map onto the two that remain: a `stt_model` ending in `.gguf` is used as named,
one containing `110m` is the 110M Parakeet, anything else is Parakeet v2 at Q4_K_M.
`stt_device` `cpu` skips the GPU; every other value tries Vulkan first, then the CPU.

On Wayland the first grant is asked for from the tray menu ("Ask my desktop"). After that the
restore token starts the input session with no dialog.

Switches for testing, all environment variables:

| Variable | Effect |
|---|---|
| `CADENT_IDLE_UNLOAD_S` | Idle seconds before the worker is ended. Default 300 |
| `CADENT_FAKE_MIC` | A WAV file returned as the capture of every dictation |
| `CADENT_TEST_SIGNALS` | `SIGUSR1` and `SIGUSR2` stand in for hotkey down and up |
| `CADENT_ASK_PERMISSION` | Ask for the portal grants at start, without the tray |
| `CADENT_PASTE` | `portal`, `data-control` or `none`: force the Wayland paste mechanism |
| `CADENT_LOG_TEXT` | Log each transcript |
| `CADENT_TEST_TEXT` | Insert this text in place of the transcript |
| `CADENT_APP_ID` | The app id registered with the portal. Default `com.mikeallisonjs.cadent` |
| `CADENT_ENGINE_LOG` | Let the engine log to stderr |

## Measured

On seven: i7-6700HQ (4 cores, 8 threads), 15 GiB, GTX 1060 6 GB on driver 580.196.07, CachyOS,
Plasma 6.8.2, xdg-desktop-portal 1.22.1. Scripts are in `bench/`.

### Idle memory, worker unloaded

`/proc/<pid>/smaps_rollup` summed over the process tree every 10 s for 130 s (`bench/bar1.sh`).

| Session | State | RSS | PSS | Anonymous | CPU |
|---|---|---|---|---|---|
| Real KDE Wayland session | before any dictation | **6.9 MiB** | 4.3 | 0.9 | 0.015% of one core |
| Real KDE Wayland session | after a dictation from the real microphone | **9.7 MiB** | 5.7 | 2.0 | 0.000% |
| X11 (private Xwayland), with the pill | after a dictation | 10.6 MiB | 6.6 | 2.9 | not sampled |
| Same code as **one** executable, real Wayland session | before, then after a dictation | 16.8, then 19.4 MiB | 12.5, 13.9 | 1.0, 2.1 | 0.007% |

The single executable is the arrangement the research note names. It maps the engine and its
embedded Vulkan shaders into the resident process, which costs about 10 MiB of file-backed
pages, so this prototype builds two.

With the model loaded the resident process is unchanged and the worker holds, for Parakeet v2
after four runs: 196 MiB RSS and 519 MiB of GPU memory on Vulkan; 872 MiB RSS on the CPU, of
which 367 MiB is anonymous and 471 MiB is the mapped file.

### Hotkey release to text

Seconds, median of 7. Release is the stop action leaving the hotkey tap; text is the call that
inserts it. The Rust rows went through the real XRecord hotkey with the clip as the capture
(`bench/bar2.sh`). Today's row is the app's own `Pipeline` with its real Parakeet engine and a
recording injector, from source at `92ef419` (`bench/today.py`).

| | 3.5 s clip | 11.0 s | 22.0 s |
|---|---|---|---|
| Today: Parakeet v2 int8, ONNX Runtime, landed on the CPU | 0.460 | 0.825 | 1.590 |
| **Prototype, `auto`: v2 Q4_K_M on Vulkan (GTX 1060)** | **0.123** | **0.326** | **0.541** |
| Prototype, `cpu`: v2 Q4_K_M, 4 threads | 0.374 | 1.068 | 2.192 |

Inserting adds 4, 13 and 27 ms for XTEST typing, or about 153 ms for a paste, 150 of which is
the settle delay before the clipboard is restored.

### The engine alone

Seconds, median of 7, through the seam and the worker (`bench/engine.sh`).

| Model | Backend | 3.5 s | 11.0 s | 22.0 s | Ready after launch |
|---|---|---|---|---|---|
| Parakeet v2 Q4_K_M | CPU, 4 threads | 0.354 | 1.051 | 2.174 | 0.5 s (1.5 s from a cold file) |
| Parakeet v2 Q4_K_M | Vulkan | 0.101 | 0.318 | 0.537 | 1.3 s (8.8 s the first time) |
| Parakeet 110M Q8_0 | CPU, 4 threads | 0.121 | 0.345 | 0.758 | 0.2 s |
| Parakeet 110M Q8_0 | Vulkan | 0.052 | 0.147 | 0.220 | 0.6 s (1.9 s the first time) |

Eight threads were not faster than four on the CPU.

## Not done

This list is the first prototype's. The Linux sections at the end of this file say what
has been done since; the last line is all of it that still holds.

- No settings window, wizard, history, cleanup, vocabulary, snippets, downloader or autostart.
- Only the dictate chord is bound; the cleanup tap is not.
- `zwp_virtual_keyboard_v1` is probed and not used, so wlroots compositors are not covered.
- The focused app is `WM_CLASS` on X11 and `unknown` on Wayland. Per-app overrides therefore
  only match on X11, and by class name, not desktop id.
- Nothing is auto-learned and `config.json` is never written.
- No pill on Wayland, as ADR 0014 has it.

## Windows

The second platform layer, behind the same traits: the same resident process does the whole
loop on Windows. The sections above are the Linux prototype and are unchanged.

### What is here

| Part | How | File |
|---|---|---|
| Tray | `Shell_NotifyIcon` on a hidden window; a click pauses or resumes, a right click opens the menu. The mark is painted from the same silhouettes, in the taskbar's ink (ADR 0006) | `src/platform/win32/shell.rs`, `src/tray/win32.rs` |
| Hotkey | `WH_KEYBOARD_LL` on a thread of its own, watching only. Sided modifiers; Cadent's own input ignored; a dummy key keeps Ctrl+Win from opening Start | `src/platform/win32/input.rs` |
| Capture | `cpal` on WASAPI, opened on press and closed on release. `src/audio.rs` is unchanged | `src/audio.rs` |
| Speech | The same worker and protocol, Vulkan then CPU, with PR #249's and PR #250's findings applied (below) | `src/speech/` |
| Typing | `SendInput` with `KEYEVENTF_UNICODE`, one batch, after the modifiers are let go | `src/platform/win32/input.rs` |
| Paste | Clipboard write with the history exclusion format, Ctrl+V, settle, then a text-only restore if the sequence number has not moved | `src/platform/win32/clipboard.rs` |
| App identity | The executable name of the foreground window's process (ADR 0004), and whether that window is elevated | `src/platform/win32/focus.rs` |
| Pill | A layered, click-through, never-activated, topmost window, painted by hand: one red dot while recording, three grey dots while the text is on its way | `src/platform/win32/shell.rs` |

No UI toolkit is linked. The resident process loads `user32`, `gdi32`, `shell32`, `ole32` and
the audio endpoint library, and neither Vulkan nor the engine.

What the Windows findings turned into:

- **Throttling.** Both processes opt out of EcoQoS at start. Read back with
  `GetProcessInformation`, both report the opt-out as set.
- **Warm-up at several lengths.** As on Linux: silences of 1, 4, 12 and 30 s on the first GPU
  load of a run.
- **`GGML_VK_DISABLE_COOPMAT2=1`.** Set through the C runtime (`_putenv_s`). Rust's
  `std::env::set_var` does not reach the engine's `getenv` on Windows, so the Linux prototype's
  code set nothing here; see "Contradictions" below.
- **Exit to give memory back.** Unchanged: unloading ends the worker.
- **The worker is started detached**, so it has no console window and no console host beside it.

### What shared code changed, and why

- `platform/mod.rs`: the Linux assembly (`Session`, `detect_session`, `create`) is now behind
  `cfg(target_os = "linux")`. Two trait methods were added, both with defaults that do nothing:
  `Keyboard::send_mask_key` and `FocusedApp::injection_blocked`. `inject.rs` asks the second
  before it sends anything, as `inject.py` does.
- `tray.rs`: it returned `ksni` types. The mark painting now returns a plain silhouette, and
  the D-Bus transport moved to `tray/sni.rs` with no change in behaviour. The 16 and 20 pixel
  rasters are embedded as well; Linux still offers only 24, 32 and 48.
- `keys.rs`: keys still cross the seam as X keysyms on every OS. Windows translates virtual-key
  codes at its edge, so `chord.rs` and `inject.rs` did not change shape.
- `config.rs`: `CADENT_DATA_DIR`, the Windows data directory (`%LOCALAPPDATA%\Cadent`), and
  the rules Cadent ships for Windows when `app_overrides` is absent.
- `speech/session.rs`, `speech/worker.rs`: the POSIX calls (`kill`, `dup2`, the signal mask)
  have Windows counterparts; the worker's name takes the platform's suffix.
- `speech/runtime.rs`: the engine's switch is set through the C runtime on Windows.
- `resident.rs`: signals are POSIX; on Windows a named event ends the loop, and a polite
  `WM_CLOSE` does too. The mask key is asked for from the hotkey tap.
- `Cargo.toml`: `cpal` and `png` were Linux-only dependencies.

### Build

Needs Rust 1.82 or later, the MSVC build tools, CMake, Ninja, and the Vulkan SDK for its
headers, `glslc` and `vulkan-1.lib`. The SDK installs without admin rights:

```sh
vulkan_sdk.exe --root C:\path\VulkanSDK --accept-licenses --default-answer --confirm-command install copy_only=1
export VULKAN_SDK='C:\path\VulkanSDK' LIB='C:\path\VulkanSDK\Lib' PATH="/c/path/VulkanSDK/Bin:$PATH"
cd rust
cargo build --release
cargo test --release                  # 43 tests, one more with --ignored
cargo test --release -- --ignored     # writes the real clipboard, and puts it back
```

`cadent.exe` is 0.9 MiB and `cadent-speech.exe` 48 MiB.

### Run

Put the model files in `%LOCALAPPDATA%\Cadent\models\transcribe-cpp\`, or name one by its full
path in `stt_model`, and run `cadent.exe` with `cadent-speech.exe` beside it. To keep it away
from an installed Cadent's data, set `CADENT_DATA_DIR` to a scratch directory holding a
`config.json`. The prototype does not take the installed app's single-instance mutex, so the
two can run side by side; with the same hotkey both would dictate.

Switches and test drivers added with Windows, besides those in the table above:

| Variable or argument | Effect |
|---|---|
| `CADENT_DATA_DIR` | The data directory (also on Linux) |
| `CADENT_TEST_SIGNALS` | `cadent signal <pid> down` and `up` stand in for the hotkey. `cadent signal <pid> quit` always works |
| `CADENT_TEST_INJECTED_KEYS` | Keys sent by a test driver count as pressed by hand |
| `CADENT_ONLY_APP` | Insert only into this app; anything else is left alone (also on Linux) |
| `cadent text-target <log> <lifetime-s> <idle-s>` | A window with one text box that writes down what arrives |
| `cadent press-keys <combo> <ms> <pid>` | Hold a chord, only while a window of `pid` has the focus |
| `cadent-speech resident` | The resident process and the worker from one executable |

### Measured

On beast: i9-13900KS (8 P-cores, 16 E-cores), RTX 4090 on driver 32.0.16.2114, Windows 11 Pro
26100, a 3840-pixel-wide display at 200%. The machine was otherwise idle (11 to 13% CPU) and
nobody was at it. Parakeet v2 Q4_K_M throughout, 8 threads on the CPU. Scripts are in
`bench/win/`; they read `data-<name>\config.json`, `clips\` and `target\release\` under
`CADENT_SCRATCH`, and refuse a data directory that is not a scratch one.

#### 1. Idle memory, worker unloaded

Summed over the process tree every 10 s for 135 s (`bench/win/bar1.ps1`). Private working set
is what the process alone holds in RAM; committed is its private bytes.

| | Private working set | Working set | Committed | CPU |
|---|---|---|---|---|
| Before any dictation | **1.2 MiB** | 10.5 | **1.8 MiB** | 0.000% of one core |
| After a dictation from the real microphone | **2.1 MiB** | 15.1 | **3.0 MiB** | 0.000% |
| After 20 dictations from a clip | 2.2 MiB | 11.6 | 2.9 MiB | not sampled |
| The same code as **one** executable, before a dictation | 1.5 MiB | 12.2 | 2.7 MiB | 0.000% |
| One executable, after a dictation from the microphone | 2.2 MiB | 16.6 | 4.1 MiB | 0.000% |
| Today's app, no model loaded (PR #250) | 57 | not given | 65 MiB | 0 to 0.4% |

Every sample in a run was the same to 0.1 MiB. One executable costs 0.3 MiB of private memory,
0.9 MiB committed and 1.7 MiB of working set here, against about 10 MiB on Linux, because
Windows does not count the engine's untouched pages. It is still not free, and the single
file would be 48 MiB, so the prototype keeps two. The one-executable rows leave out a console
host (1.1 MiB private) that the test build got for being a console program.

#### 2. Hotkey release to text

Seconds, median of 7 after one discarded run (`bench/win/bar2.ps1`). Release is the stop
action reaching the loop; text is the call that inserts it. The clip is the capture, and the
stop action came from a named event, not the hook; the hook's own path is exercised below.
Today's rows are the whole `CadentApp` from source through PR #249's harness, re-run the same
night.

| | 3.5 s clip | 11.0 s | 19.1 s |
|---|---|---|---|
| Today, v2 int8 on DirectML | 0.140 | 0.482 | 0.503 |
| Today, v2 int8 on the CPU | 0.335 | 0.476 | 0.686 |
| **Prototype, `auto`: Vulkan** | **0.097** | **0.117** | **0.162** |
| **Prototype, `cpu`** | **0.134** | **0.345** | **0.572** |
| Prototype on Vulkan before the switch reached the engine | 0.066 | 0.098 | 0.137 |
| PR #249's Python worker on Vulkan, for reference | 0.09 | 0.12 | 0.15 |

Inserting adds 27 to 67 ms for typing 20 to 54 characters, and 154 ms for a paste, 150 of
which is the settle delay.

#### 3. Launch to ready, and memory with the model loaded

From process start to the model having answered its warm-up (`bench/win/bar3.ps1`).

| | Vulkan | CPU |
|---|---|---|
| First run, under a worker name the driver has not seen | 3.5 s, twice (shaders: 0.96, 0.72, 0.96 and 0.17 s) | not applicable |
| Later runs | 0.70 to 0.71 s | 0.36 s |
| Today's app (same night; PR #250 gives 10.5 and 7.5 s after its fix) | 17.1 s on DirectML | 9.4 s |
| First dictation after an idle unload, 11 s clip, a hold of about 0.4 s | 0.33 s | 0.40 s |

Before the switch reached the engine the first run took 9.5 and 9.8 s.

| MiB, worker only | Private working set | Working set | Committed |
|---|---|---|---|
| Vulkan, just loaded | 88 | 120 | 580 |
| Vulkan, after 20 dictations of the 11 s clip | 114 | 147 | 1,172 |
| Vulkan, over 600 runs of five clip lengths | 124 to 161 | not sampled | 1,349 to 1,821 |
| CPU, just loaded | 336 | 816 | 361 |
| CPU, after 20 dictations | 350 | 830 | 363 |
| After the idle unload, either | 0 | 0 | 0 |

The resident process stays at 2.2 MiB private and 2.9 MiB committed through all of it. GPU
memory was not measured.

#### 4. Behaviour against the ADRs and the win32 tests

Exercised on the live desktop (`bench/win/live.ps1`), into a window the script opened, after
the machine had been untouched for two minutes:

- A hold of Ctrl+Win, seen by the real keyboard hook, started and stopped a dictation, and
  the transcript was typed into the window. The same with right Ctrl and right Win.
- Typing `naïve café — ✓ 日本語 😀`, surrogate pair included.
- `injection_method` `clipboard`: one paste, and the clipboard back to what it held.
- A per-app override matched on the executable name, case-insensitively, and pasted with its
  own settle delay. An override of `notify-only` inserted nothing.
- The clipboard was the same before and after every step.

Exercised with no input sent (`bench/win/pill.ps1`, `bench/win/behave.ps1`, `bar1.ps1`):

- The pill: shown centred above the taskbar in both states, hidden afterwards, never the
  foreground window, with the layered, transparent, no-activate and topmost styles set.
- Capture from the default microphone: 1.3 to 1.4 s from a 1.5 s hold. The room was silent.
- A tray click, sent as the message the shell sends: paused, then resumed.
- `WM_CLOSE`: the loop ended and the worker with it.
- No usable Vulkan driver: the GPU rung failed and the model loaded on the CPU.
- The worker killed between dictations: the next dictation restarted it on the CPU and
  returned its text.
- The resident process killed outright: the worker was gone within 2 s.

In tests only:

- The injection ladder, including the last resort and a copy by someone else not being
  overwritten (`inject.rs`, shared with Linux).
- An elevated window turning a dictation into notify-only, with a fake. The elevation check
  itself ran against this process only.
- The tray icon as Windows draws it: each mark drawn through `DrawIconEx` onto black and
  onto white and read back.
- The clipboard with and without the exclusion format, on the real clipboard.
- The Windows default override table, the virtual-key table, and the chord grammar over it.

Not reproduced yet:

- Auto-learning an override after a typing failure (ADR 0001); `config.json` is never written.
- The single-instance guard, run at login, and the cleanup chord.
- The tray ink is re-read when Windows announces a settings change. ADR 0006 has a registry
  watch on a thread, for a reason that no longer applies: this process has a window.
- `open_path`'s refusal of files that are not Cadent's, text scale, and the animations
  setting, which only the windows that are out of scope use.
- The overlay settings in `config.json`, the level meter, and any display but the primary one.
- Typing is chunked by character where `inject.py` chunks by UTF-16 unit.

Could not be tested:

- A key pressed by hand. The hook saw synthetic keys and was told to count them.
- Speech from the microphone, and a mouse click on the tray icon or its menu.
- Whether Start would have opened without the mask key.
- A real elevated window, a contrast theme, and a taskbar switched to light.
- Terminals, Notepad and Remote Desktop, which the shipped overrides are for.
- A worker that hangs, and any GPU but this one.

### Contradictions

- **The Linux prototype's switch did nothing on Windows.** With `std::env::set_var` the
  worker's committed memory reached 3.0 to 3.3 GiB within 14 s of back-to-back runs. Set
  through the C runtime it held at 1.3 to 1.8 GiB over 600 runs, which is what PR #249 found.
- **The switch costs speed in real use.** PR #249 measured none. In dictations a few seconds
  apart it costs 20 to 30 ms each (0.097 against 0.066 s on the 3.5 s clip). Back to back in
  the bench it was faster with the switch.
- **The switch also shortens the first run**, from 9.5 to 3.5 s, which is the 3 to 5 s the
  research note gives.
- **"One executable costs no second artifact"** was 10 MiB wrong on Linux. On Windows it is
  under 1 MiB.
- **Reuse "as is"** held for `chord.rs`, `inject.rs`, the protocol, `inprocess.rs`,
  `audio.rs`, `wav.rs` and `bench.rs`. It did not hold for `runtime.rs` (above), `tray.rs`
  (it returned `ksni` types), `platform/mod.rs` (it held Linux's assembly, and two traits
  were too narrow) or `config.rs` (the data directory and the default overrides).
  `tray_ink_is_dark` cannot carry a contrast theme's colour, so the Windows tray does not use it.
- **Sending input from inside the keyboard hook froze it.** `SendInput` re-enters the hook
  before it returns. The mask key is therefore sent from another thread.

### Second slice: what Cadent does without a window open

The first slice did the dictation loop. This one adds what today's app does around it, short
of the settings window, the wizard and the history view, and it replaces the first slice's
"Not reproduced yet" list above. Shared logic is in modules that
`cargo test` runs on every OS; the Windows-only parts are under `src/platform/win32/`.

| Behaviour | How | File |
|---|---|---|
| Vocabulary correction | `vocabulary.py` ported. Similarity and Metaphone must agree, same thresholds; held to 853 answers written by today's app | `src/vocabulary.rs`, `src/metaphone.rs` |
| Snippets | `snippets.py` ported | `src/snippets.rs` |
| The pipeline | transcribe, persist, snippets, vocabulary, cleanup, insert, report, in today's order | `src/pipeline.rs` |
| History | `history.db` in today's schema, the pending row written before insertion | `src/history.rs` |
| Writing `config.json` | Per-key, atomic, in the bytes today's app writes; a file that cannot be read is never written | `src/store.rs` |
| Auto-learning an override | After typing fails and the paste works: remembered for the next dictation and written to `config.json` | `src/inject.rs`, `src/resident.rs` |
| Typing in chunks | By UTF-16 unit, as `inject.py` counts, never through a surrogate pair | `src/inject.rs` |
| Pill states | The seven states, the hide toggle, the 400 ms floor and the timeouts | `src/pill.rs` |
| The pill itself | Today's capsule: glyph, 14-bar level meter, label; on the display of the focused window; at the place `config.json` names | `src/platform/win32/overlay.rs`, `paint.rs` |
| Tray | Today's status line and tooltip from the fault ledger; cleanup, pause and run at login as ticks; notifications | `src/ledger.rs`, `src/platform/win32/shell.rs` |
| Tray ink | Re-read whenever Windows announces a setting, theme or colour change | `src/platform/win32/shell.rs` |
| Single instance | A named mutex | `src/platform/win32/autostart.rs` |
| Run at login | A value under the user's `Run` key | `src/platform/win32/autostart.rs` |
| Model ladder | v2 Q4_K_M by default; the 110M model on the CPU rung where the CPU has fewer than four cores | `src/models.rs` |
| Downloads | One file at a time over plain HTTP, resumed from a `.part` file, checked against a pinned SHA-256 | `src/fetch.rs` |

#### Where it differs from today's app

- **Names.** The mutex is `Local\Cadent-rs-single-instance` and the `Run` value is
  `Cadent (Rust prototype)`. Today's are `Local\Cadent-single-instance` and `Cadent`. With
  today's names the two apps would shut each other out and overwrite each other's login
  entry, and this one has to run beside an installed Cadent while it is a prototype.
- **The login entry names the data directory** when the app was started on one through
  `CADENT_DATA_DIR`, as `--data-dir "<path>"`. A login sets no variables, and without it a
  copy tried on a scratch directory would come back on the real one.
- **Run at login is a tick in the tray menu.** Today it is a switch in Settings, which this
  has none of. The menu leaves out Settings and History for the same reason.
- **A stopped download resumes.** Today's starts over, because the library it uses throws the
  partial file away. Quitting also stops a download and keeps what arrived.
- **A finished download is checked** against the SHA-256 of the commit it names. Today's
  trusts the library. A file that fails is deleted.
- **A missing speech model is downloaded at start**, with the notice today's app shows when
  `config.json` names a model that is not on disk. Today a fresh install goes through the
  wizard first. There is no wizard here.
- **The model's hint is the vocabulary's terms, all of them.** Today's hint is cut to
  Whisper's token budget, and Parakeet on ONNX takes none. This engine takes a list.
- **A speech failure is retried on the CPU inside the same dictation** by the worker's
  session, and the tray says so afterwards. Today's app loses that dictation and reloads.
- **The pill has no shadow and does not fade.** It appears and goes.
- **A new `config.json` is seeded with today's defaults**, including a speech model this
  engine maps onto its own default, so that today's app can read the file back unchanged.
- **Case folding in the vocabulary is lowercase plus `ß`**, not Python's full `casefold`.

#### Shared code this slice changed

- `platform/mod.rs`: `Pill` gained `show_frame`, `set_level`, `place` and `set_theme`, all
  with defaults. `show_frame` falls back to `show`, so a pill that draws three states keeps
  working: it shows recording and working, and hides for the states that are a label.
  `autostart()`, `single_instance()` and `physical_cores()` are new and answer "none",
  "yes" and "unknown" off Windows.
- `tray.rs`: `View` gained `tooltip`, `cleanup`, `autostart` and `downloading`; `Command`
  gained `ToggleCleanup`, `ToggleAutostart` and `CancelDownload`. `status` is now today's
  header line and starts with "Cadent", so a transport that prefixes it should show
  `tooltip` instead. `Tray::notify` writes to the log off Windows.
- `tray/sni.rs`: the title and tooltip come from the view; a cleanup item and a
  cancel-download item were added.
- `resident.rs`: rewritten around the pipeline. Each dictation runs on its own thread and
  comes back as a report. It still starts through `platform::host`.
- `speech/mod.rs`, `speech/session.rs`: `ModelSpec` gained `cpu_path`, and the worker's
  launch helpers are public for the downloader.
- `audio.rs`: the recorder publishes the level of the last buffer.
- `config.rs`: every field today's app writes is parsed.
- `Cargo.toml`: `rusqlite` (bundled SQLite), `ureq`, `sha2`, `unicode-normalization`,
  `unicode-general-category`; `serde_json` keeps key order.

Not run on Linux or macOS: the new tray items, the pill fallback, and the notices that now
go to the log there. They compile on Linux in a container and were not compiled for macOS.

Switches added in this slice:

| Variable or argument | Effect |
|---|---|
| `--data-dir <path>` | The data directory, as `CADENT_DATA_DIR`; what the login entry uses |
| `CADENT_LLAMA_SERVER` | Where `llama-server` is, when not in `llama-server\` beside the executable |
| `CADENT_NO_TOASTS` | Notifications go to the log only |
| `CADENT_TEST_TEXT` | Several texts separated by `\|` are given in turn |
| `CADENT_TEST_NO_INPUT` | Send no input; answer as the injector would for this app name if typing failed |
| `CADENT_TEST_TYPING_FAILS` | Typing reports a short send, so the paste rung runs |
| `CADENT_TEST_PHYSICAL_CORES` | Stand in for the core count |
| `cadent signal <pid> pause\|cleanup\|autostart\|cancel-download` | What the tray's menu asks for |

#### Cleanup, and the cleanup chord

Cleanup is today's, behind a seam of its own: the prompts, the diff guard, the deadline and
the load-on-toggle rule are `cleanup.py` ported (`src/cleanup.rs`, held to 300 verdicts and 42
`difflib` ratios written by today's app), and the model sits behind `Generator`. The chord
is `TapChord` ported (`src/chord.rs`): it fires once, on the release of a clean tap of
`cleanup_hotkey`, and the hook that feeds the dictation chord feeds it too.

**The worker is llama.cpp's own `llama-server`, started as a child** (`src/cleanup_server.rs`).
That is route 2 of `docs/research/native-host-language.md` §6. Why it and not route 1, a
second executable of ours that links llama.cpp:

- **Nothing to build, on any OS.** llama.cpp publishes the server for Windows, macOS and
  Linux per backend. Route 1 means every platform builds llama.cpp with its GPU backend, and
  the Rust bindings need `libclang` on top. On this machine that build failed three times on
  Windows' path-length limit inside llama.cpp's nested shader build, so route 1 was not
  measured.
- **One package stays one package.** Route 1 needs a second Cargo package, because one
  package cannot link two copies of ggml.
- **The model's own chat template is applied as written**, by the server's Jinja engine, as
  today's `llama-cpp-python` applies it. Route 1 goes through llama.cpp's built-in list of
  known templates.
- **The shared code is plain `std`**: a child process and a socket. The macOS and Linux
  ports can use it without a line of platform code, once their `llama-server` is beside the
  executable.

What route 2 costs: a second vendor's binary to pin and ship (31 MiB zipped, 62 MiB for the
server and its libraries, of which 21 MiB is fourteen CPU variants a machine never loads); a
port on the loopback interface; and no say over the engine beyond its command line.

How the rules this slice was given are met:

- **The model lives only while cleanup is wanted.** Cleanup on and not paused starts the
  server; cleanup off, a pause or a quit ends it. A toggle-off that lands mid-load still ends
  with nothing resident. A change of mind is one more call; the starting and ending run one
  at a time on a thread of their own.
- **It gives its memory back by exiting**, as the speech worker does.
- **It closes its model on every exit path** in the only way open to a program that is not
  ours: it is stopped outright, which runs none of the engine's teardown. The research note
  names that as the other safe path, and it is the one that is safe on a Mac.
- **It is opted out of Windows throttling** from outside, by its parent, and reads back as
  opted out.
- **It cannot outlive Cadent.** On Windows it is in a job that the system ends when the
  resident process ends, however it ends. `platform::adopt_child` is the seam; off Windows it
  does nothing yet, so there a killed resident process leaves the server running.
- **Nobody else can use it.** It listens on 127.0.0.1 only, on a port the system picks, and
  answers only requests carrying a key made for that run.
- **A GPU that is not there is not assumed.** The server is asked for its devices before the
  GPU rung is tried, because told to use a GPU it does not have it runs on the processor and
  says nothing. A rung proves itself by generating a token.

Where it differs from today's app:

- **A cleanup that misses its deadline is abandoned**, by hanging up, and the next dictation
  can be cleaned. Today's keeps generating and returns raw text until it finishes.
- **A worker that dies is noticed** at the next dictation: the tray says cleanup is
  unavailable, and toggling it loads again. Today's cleanup shares the app's process.
- **`llama-server` is not downloaded.** It is expected in a `llama-server` folder beside the
  executable, or where `CADENT_LLAMA_SERVER` says, as part of what an installer lays down.
  The cleanup model is downloaded on first use, as today.
- **The toast on a toggle comes only from the chord**, as today; the tray's tick is its own
  feedback.

#### Measured in the second slice

On beast, idle, nobody at it. Cleanup model: Qwen3 4B Instruct 2507 at Q4_K_M, today's default.
`llama-server` is build b13842, Vulkan. Today's figures are today's `Cleaner` on
`llama-cpp-python` 0.3.38 in a bare Python process (`bench/win/today_cleanup.py`), not the
whole app.

**Idle, both workers unloaded** (`bar1.ps1`, 135 s): 1.5 MiB private working set and 2.2 MiB
committed before any dictation; 2.1 and 3.2 MiB after one from the real microphone; 0.000% of
one core. SQLite is linked in and is only in memory while a dictation is being recorded.

**Hotkey release to text, cleanup off** (`bar2.ps1`, median of 7): 0.100, 0.120 and 0.163 s
on Vulkan for the 3.5, 11 and 19.1 s clips; 0.130, 0.326 and 0.557 s on the CPU. History,
snippets and vocabulary add about 3 ms to the first slice's figures.

**Cleanup** (`clean.ps1`): 15 dictated transcripts with fillers and repeats, five each of
about 11, 30 and 60 words, a different one each time, two seconds apart.

| Seconds, median of 5 | about 11 words | about 30 | about 60 |
|---|---|---|---|
| Today, GPU, cleanup alone | 0.147 | 0.290 | 0.466 |
| **Prototype, GPU, cleanup alone** | **0.115** | **0.235** | **0.343** |
| **Prototype, GPU, release to cleaned text** | **0.183** | **0.302** | **0.407** |
| Today, CPU, cleanup alone | 1.068 | 2.922 | 5.296 |
| **Prototype, CPU, cleanup alone** | **0.653** | **1.619** | **3.505** |
| **Prototype, CPU, release to cleaned text** | **0.794** | **1.751** | **3.671** |

- Run back to back with no gap, today's GPU figures are 0.068, 0.143 and 0.318 s. The
  prototype was not run that way.
- 14 of 15 cleaned texts are word for word today's on the GPU, and 11 of 15 on the CPU. The
  rest differ by a word or a sentence break. The two llama.cpp builds are months apart.
- The first cleanup after a load takes 0.41 s on the GPU where a warm one takes 0.12 s.
- Today's CPU run uses a thread per physical core, 24 here, and so does the prototype.

| | Today | Prototype |
|---|---|---|
| Load, GPU | 1.9 to 2.9 s | 2.3 to 2.6 s; 10.3 s the first time this server ran |
| Load, CPU | 1.8 s | 2.4 to 2.6 s |
| Cleanup model loaded on the GPU, private / committed | 169 / 4,627 MiB | 190 / 3,327 MiB |
| The same after 16 cleanups | 258 / 4,753 MiB | 568 / 4,343 MiB |
| Cleanup model loaded on the CPU, private / committed | 743 / 2,552 MiB | 2,369 / 2,510 MiB |
| After cleanup is switched off | 174 / 1,003 MiB still held | 0: the process is gone |

- **Both workers loaded on the GPU at once:** the whole tree holds 279 MiB private and
  3,909 MiB committed, and 658 and 4,926 MiB after 16 dictations. Speech took 31 to 125 ms
  beside cleanup. The resident process stays at 2.4 MiB.
- On the CPU the server's private memory is three times today's, which is what it would be
  if today's maps the model file and the server holds a copy of its own. Not looked into.
- GPU memory was not measured.

#### What was exercised, and how

A Windows Security prompt that something else raised at 09:28 held the foreground for the
whole of this slice. It was left alone. So nothing that needs the keyboard focus was run on
the live desktop this time: no typing or pasting into a window, and no chord through the
hook. What was run sent no input.

Through events, with no input sent (`bench/win/behave2.ps1`, `behave3.ps1`, `pill.ps1`,
`resume.ps1`, `clean.ps1`):

- Vocabulary and snippets on a live run, re-read between dictations, and the rows they leave
  in `history.db`.
- A rule learned after typing fails, used by the next dictation, and written to
  `config.json` with every other key and a comment kept. The inserter was a stand-in that
  sends nothing and answers as the injector would.
- Pause and cleanup written to `config.json` a key at a time.
- A second copy leaving at once.
- Run at login switched on and off: the value written, read back, and removed, with nothing
  left behind and the installed app's value never opened.
- The pill in recording, transcribing, failure and paused states, its captures, its place
  from `config.json`, and `show_overlay` off hiding activity but not a failure.
- The slow-CPU row, with the core count overridden.
- A speech model downloaded, the first attempt ended part way, the second carrying on from
  335 MB, and the SHA-256 matching. The same on the 2.5 GB cleanup model.
- Cleanup on the GPU and the CPU; no server; a model nobody knows; the worker killed; a
  toggle-off mid-load; the resident process killed; the pause rule.

In tests only: the tap chord, typing in UTF-16 chunks, the tray's menu, the ink for a
contrast theme, the pill's layout and its place on a second display. The tray's "Cancel
download" was not exercised; quitting stops a download through the same call, and was.

Not reproduced yet: the settings window, the wizard and the history view; the pill's shadow
and fades; the GPU support pack, which this engine has no use for.

Could not be tested: a key pressed by hand; speech from the microphone; a mouse click on the
tray; anything typed or pasted in this slice; a notification on screen (they were written to
the log); a second display, which beast does not have; a taskbar switched to light while
Cadent runs; a contrast theme.

#### Try it by hand

A built copy is on beast at `C:\Users\djmik\cadent-bench-scratch\rs-win\try`, with
`llama-server` beside it and a data directory of its own. Its `config.json` binds
Ctrl+Alt+F9 to dictate (tap or hold) and Ctrl+Alt+F10 to toggle cleanup, which are not
Cadent's defaults, so an installed Cadent on Ctrl+Win does not answer them. Its speech and
cleanup models are the ones already in the scratch directory, so it downloads nothing.

```powershell
& 'C:\Users\djmik\cadent-bench-scratch\rs-win\try\cadent.exe' --data-dir 'C:\Users\djmik\cadent-bench-scratch\rs-win\try\data'
```

It shows a tray icon of its own: click it to pause, right-click for the menu and Quit. Its
log is `try\data\cadent-rs.log`. It writes nothing outside `try\data` unless "Start with
Windows" is ticked, which adds the `Cadent (Rust prototype)` value under the user's `Run`
key; untick it to take the value out.

#### The settings window's toolkit

Not built. Open question 5 of the research note is answered with evidence instead: the
General page three ways (`slint` in software, `egui`, the system webview), each as a program
of its own under `settings-eval/`, with captures, memory, size and the UI Automation tree in
`docs/research/settings-window-toolkit.md`. In short, while open: `slint` holds 11 MiB,
`egui` 105 MiB, the webview 70 MiB across seven processes. The note recommends `slint` and
says what it would still need.

### Third slice: the windows

Step 4 of `docs/research/native-host-language.md` §8, on Windows: the settings window, the
first-run wizard and the history view, in `slint` drawn in software, as a process of their
own that is gone when the window is closed. The resident process links none of it.

#### What is here

| File | What it is |
|---|---|
| `settings/` | A second package in this workspace, `cadent-settings`: one executable that is all three windows, one window to a process. `--window settings\|wizard\|history`, `--pane`, `--data-dir`. |
| `settings/ui/controls.slint` | Every control, drawn here and not taken from a widget style: button, check box, drop-down (with the two-line rows and chip of the model pickers), text box, text area, spin box, table, progress bar, meter, scroll area. Each is a `FocusScope`, so the element that takes the keyboard is the one that carries the role and the name. |
| `settings/ui/app.slint` | The three windows. Each is a list of items the program writes: a title, a card row with one control, a table, a notice. The markup knows how an item looks and what it tells a screen reader, and nothing about what it means. |
| `settings/src/view.rs` | That list as plain data, so what a pane says can be tested with no window. A pane always writes the same number of items in the same order, so the window updates them in place and a control keeps the keyboard when something above it appears. |
| `settings/src/panes/*.rs` | The six panes: General, Hotkeys, Speech & cleanup, Vocabulary & snippets, App overrides, History. Today's copy, today's rules. |
| `settings/src/settings.rs`, `wizard.rs`, `history_view.rs` | The three windows' own logic: the sidebar, banners and the "move overlay" card; the wizard's pages and its gate; search, copy, detail, delete and delete all. |
| `settings/src/theme.rs`, `sys.rs` | Today's light and dark tokens; the system's own colours under a contrast theme; the system's text size and its animation setting. Windows is filled in, the others answer plainly. |
| `settings/src/keyboard.rs` | The keyboard, tested through the real markup on the toolkit's testing backend, with no screen. |
| `src/uihost.rs`, `src/link.rs` | The resident process's side: at most one process for each window, and what the two say to each other over the window's standard input and output, one JSON object to a line. |
| `src/facts.rs` | What the windows say that differs by OS: permission copy (ADR 0012), modifier captions, what run at login is called, where the app picker gets its list. One function of the OS and the session, so every OS's column is tested on every OS. |
| `src/recorder.rs`, `src/jsonstore.rs` | `ChordRecorder` and `jsonstore.py`, ported. |
| `bench/win/ui.ps1`, `windows.ps1`, `today_ui.py` | Open a window on scratch data without activating it and capture it; run the resident process and its windows together; open today's window on scratch data for its tree. |
| `.github/workflows/rust.yml` | Builds, lints and tests both packages on Windows, macOS and Linux. |

#### Who owns the UI loop

The window does, in its own process, on every OS. Three reasons, in the order they matter.
A toolkit's memory then leaves with the window instead of staying in a process that idles
for days: the resident process is 1.7 MiB before the settings window opens and after it
closes. A toolkit that crashes or hangs cannot take the hotkey down with it. And nothing
has to share a main thread: AppKit already owns the resident process's on macOS for the
status item, and a second loop there would have to be the same loop. The cost is that the
two halves talk over a pipe instead of calling each other, and that a window opened with no
resident process (`cadent-settings` by hand) can change every setting but cannot record a
hotkey, download a model or move the overlay, and says so.

`config.json` stays the truth. A window writes a field and says "changed"; the resident
process reads the file again and restarts only what the difference touches (`changes()` in
`resident.rs`): the chords, the microphone, the speech worker, the cleanup model, the
overlay, the theme, retention, run at login. It does the same the other way when it writes
(pause, cleanup, a learned rule), and an open window follows. Nothing needs Cadent
restarted.

#### Shared code this slice changed

All additive; no signature another platform implements changed.

- `platform::HotkeyTap`: `stop()` and `rebind(combo)`, both with defaults. The chords are
  matched in `resident::Hotkeys`, which the loop swaps under a running tap, so a tap that
  hears every key has nothing to do in `rebind`. Windows takes its hook out in `stop`.
- `platform::FocusedApp::running_apps()`, default empty. Windows lists executable names.
- `platform::raise_running()`: what starting Cadent a second time does. Windows sets a named
  event the running copy waits on; elsewhere it answers false.
- `tray::Command`: `OpenSettings`, `OpenHistory`, `RunSetup`. `tray::View`: `setup_owed`.
  The Windows menu has "Settings…", "History…" and, while the wizard is owed, "Finish
  setup…".
- `ledger::Fault::SetupUnfinished`; `history::History` gains `search`, `delete`, `purge`
  and `app_names`; `audio` gains `input_devices()` and `Recorder::monitor`, which listens
  and keeps nothing; `CleanupSession::set_request`.
- `resident.rs`: the first run opens the wizard instead of downloading unasked, where
  `cadent-settings` is beside the executable; without it Cadent sets itself up as before.

For the other platforms to pick up, none of it done blind here. Some of it they already
have, taken up while this slice was written: the Linux tray has the three commands, the
portal tap has `rebind`, and macOS has `running_apps()`, `raise_running()` and a
single-instance guard. Still open as of `93e78cb`: the three commands in `tray/darwin.rs`;
`running_apps()` and `raise_running()` on Linux; a file dialog and the system's contrast,
text size and animation settings in `settings/src/sys.rs` for both; and whether a tray host
exists, which decides if Pause and Quit move into the window (`facts::Session::
tray_available`, true everywhere for now). No window has been opened on either.

#### Where it differs from today's windows

Forced by `slint`:

- **No tooltips.** An own-drawn control has none. The "learned" chip's explanation is a line
  under the rule instead; "Release to set, Escape to cancel" is a line under the card while
  a chord is recorded; a microphone name too long for its box is cut with an ellipsis and
  has nothing to hover.
- **Three glyphs the system font does not carry are gone or replaced**: `⟳` before each
  restart hint (dropped), `▸` in "Settings ▸ Speech & cleanup" (now `›`), and the drop-down
  arrow `▾` (now `▼`). `slint`'s software renderer did not fall back to a font that has
  them.
- **Moving the overlay.** Today a stand-in pill is dragged on the screen itself. A
  borderless, translucent, always-on-top window is not something `slint`'s software
  renderer does, so here the pill is dragged on a map of the screen inside the window (or
  moved with the arrow keys) and the real pill shows and follows while it is. Nothing is
  written until Done, as today.
- **A card takes the window over.** Moving the overlay, reading one dictation and "delete
  all" are cards in place of the page, not dialogs of their own: `slint` has no modal
  window that also confines Tab.
- **No file dialog of its own.** "Choose a file…" opens the Windows dialog directly; on the
  other platforms it does nothing until theirs is wired in.
- **What is scrolled out of view is not in the UI Automation tree** until it is scrolled
  in. Tab reaches it and the page scrolls to it, but a screen reader's own listing of the
  page stops at the fold. Qt lists everything.
- **Tables are lists.** A row is one list item named by its cells ("testapp.exe, Paste it,
  learned"), not a row of cells with column headers.
- **Nothing is announced.** Today's app raises an alert when a setting restarts an engine,
  when a download starts and ends, and when an undo is offered. Here the words are on
  screen and in the tree, and nothing speaks them unasked.

Chosen, and so open to being chosen otherwise:

- **A term is edited in two boxes under the table**, and a snippet's trigger in a box of
  its own, not in the table's cells. Today's pane has no way to rename a snippet's trigger
  at all; this one does.
- **The strategy of a rule is changed in the card under the table**, not in a drop-down in
  each row.
- **A third click on a heading returns the vocabulary to file order.** Today says "reload
  the pane".
- **Each step of a spin box is written**, where today's coalesces them.
- **A button is named by its caption** ("Run setup wizard") with its row's description,
  where today names it by its row's title ("Setup"). A chord button is "Dictation hotkey:
  Ctrl+Win".

Not here because this engine has nothing for it to do: the wizard's GPU support pack page
and the tray's GPU section (Vulkan is built in); two engines in one model list, the
Parakeet GPU gate and the note about vocabulary biasing (there is one engine, and it takes
hints); the hint-budget note. The speech list is this engine's two rows; a `config.json`
that names one of today's models shows as the default row, which is what it loads.

Not here and owed: the two notices about `config.json` being edited outside Cadent or
holding a value that is not valid (the file is read again here, so the first has nothing to
say; the second is silent); the clickable notification that opens App overrides on the rule
just learned (`--pane overrides:app.exe` does the opening; the notification does not call
it yet).

#### Measured

Beast, release build, 200% display scale. Memory is the window's process alone.

| | |
|---|---|
| Settings window open | 12.6 to 13.2 MiB private working set, 13.4 to 14.1 MiB commit, over 21 openings of every pane in every look. 14.4 MiB at most with the resident process linked. |
| Wizard open | 8.5 to 8.8 MiB private, 9.2 to 9.6 MiB commit |
| History open | 10.2 to 10.5 MiB private, 10.9 to 11.3 MiB commit |
| After close | The process is gone: nothing. |
| Start to a window | 38 to 359 ms, median 50 ms, from starting the process to a visible window, over 45 starts. From the tray's command to the window saying it is shown, by the resident process's log: 12 to 29 ms. |
| Size added | `cadent-settings.exe` is 12.5 MiB. `cadent.exe` went from 2.95 to 2.97 MiB. |
| Resident process, idle, before this slice | 1.6 to 1.7 MiB private, 2.3 MiB commit, 0.000% CPU (the second slice's build, 20 to 80 s after start, twice) |
| Resident process, idle, after | 1.6 to 1.7 MiB private, 2.3 to 2.6 MiB commit, 0.000% CPU |
| Resident process with the settings window open, and after it closed | 1.9 to 2.0 MiB private while open; 2.1 to 2.3 MiB after, having also dictated |
| Today's settings window, for scale | 86 to 89 MiB private, 832 MiB commit, 1.1 to 1.4 s to a window: `today_ui.py`, which is the window alone in a Python process and not the installed app. |

#### The UI Automation trees

Read with `System.Windows.Automation` from PowerShell, for each of the 15 pages
(`docs/research/settings-window/uia/`) and for today's 12 (`today-uia/`), today's opened by
`bench/win/today_ui.py` on a scratch data directory. Narrator was not started.

- **Every control has a name, in both.** Today's has one unnamed edit box (inside the "Add
  app" combo); this has none.
- **Every control that can be used is keyboard focusable, in both.**
- **The wizard's five pages match control for control**: the same buttons, combo box, check
  box and text, with the same names.
- **The sidebar** is a tab list of six tabs here, and a list of nine items today, three of
  them the group headings.
- **Check boxes** carry Toggle with their state, **drop-downs** Value and ExpandCollapse
  with the chosen row's words, the chip first; **the spin box** RangeValue with its limits;
  **the progress bar** a value from 0 to 100; **list rows** SelectionItem. The live test
  below works every one of them through those patterns and nothing else.
- **Fewer elements**: 20 to 37 on a settings page here against 37 to 71, since Qt also lists panes,
  groups, scroll bars and table headers. And see "scrolled out of view" above: that is
  elements this tree is missing, not noise it is spared.

#### Today's UI tests, ported and not

Today's windows have 264 tests in `test_settings_ui.py`, `test_wizard.py` and
`test_history_ui.py`, and more beside them. Here: 139 tests in `settings/`, one of which is
the 13 keyboard checks, and in the library `recorder` (7), `jsonstore` (6), `facts` (7),
`link` (3), `uihost` (8) and `resident` (7).

Ported, as tests of the same behaviour: six panes in three groups; opening on a pane and
being sent to another; instant apply with no OK or Cancel; every row's copy and its restart
hint; the microphone list with its "(not connected)" row; the theme row per platform and
the contrast reason; the overlay rows only where there is an overlay; the tier line and the
no-tray row and footer; recording a chord from the tap, the three problems, sides, Escape,
a second click and leaving the button, and that no key presses the button meanwhile; mode
and minimum hold; the desktop-owned and hotkey-off variants; the model rows, the chip rule,
recommended and warned rows by memory, cores and Metal; bring your own file, with the
dialog cancelled and answered; the runtimes behind the disclosure; the download button,
bar, caption, cancel, cancel once, late readings, failure, and a download found already
running; `vocabulary.json` and `snippets.json` row by row, blank never written, rename in
place, undo to the same place, move, filter over aliases, sort for reading only, the
duplicate warning, both empty states, an unreadable file; every rule of App overrides:
listing, sorting, plain-language strategies, knobs by strategy, paste without restore, add,
duplicate add, remove with its reason and undo, restore built-ins, the Notepad note, the
paste-shortcut warning, the picker per platform; retention and its hand-edited value; the
unreadable-config banner and "start fresh"; the permission banner per platform; the
wizard's order, gate, skip, cancel, download, permission step, hotkey copy per platform,
its last page with and without a model; history's empty and no-match states, copy, detail,
delete and delete all; the overlay's "writes nothing until Done", one write, fractions,
reset and snap; Delete in a table, Ctrl+Z, and Tab order on every page.

Not ported, with why:

- **Qt's layout and paint** (about 45): column and sidebar widths, elision and tooltips for
  long device names, separators and card borders, popup width, "painted in the theme",
  "rows are divided by one line". They test a stylesheet and widgets this does not have.
  The captures stand in for them.
- **Announcements and the focus-ring filter** (`test_a11y.py`, and the wizard's "announces"
  tests): nothing is announced here, and the ring is drawn by the control that has the
  keyboard.
- **What this engine has no use for** (about 30): the GPU pack page and its late hardware
  probe, the two-engine list and the Parakeet gate, the biasing note, the hint budget.
- **The microphone's lifetime** (about 10): listening only while the meter's page shows is
  in `main.rs` (`Meter::follow`) and is not under test; `wants_meter` is.
- **The stand-in pill's window** (about 8): there is no stand-in window.
- **Divergence and sanitize notices** (4), **the row's own strategy drop-down** (2), **the
  spin box's coalescing** (1), **the file watcher** (2): not built, or built another way,
  as above.

#### What was exercised, and how

No key was typed and nothing was clicked. The Windows Security prompt from an earlier slice
still holds beast's foreground; it was left alone and nothing here needed the foreground.

- **`bench/win/windows.ps1`**, 24 checks, all passing: the resident process on a scratch
  directory, driven by its test signals, and its windows worked through UI Automation's own
  patterns. The tray's command opens the settings window; starting Cadent a second time
  raises that window and starts no second; a dictation into an app with no rule falls back,
  the resident process learns a rule, and the rule appears in the open window; the mode
  drop-down, the spin box, the overlay check box and the theme each write `config.json` and
  the resident process applies each with no restart; run at login switched on from the tray
  ticks the box in the window, and unticking it takes the login entry away; the speech
  runtime replaces the speech worker and the next dictation lands; the history window opens
  as a second process and a new dictation appears in it; closing a window ends its process;
  quitting Cadent closes the window still open; nothing is left running.
- **`windows.ps1 -Wizard`**, 23 checks, all passing: a first run with no model opens the
  wizard by itself and downloads nothing unasked; the hotkey does nothing; the model page
  holds Next and offers Skip; Download starts the resident process's downloader and
  progress shows; Skip leaves while it runs; Cancel stops it and what arrived is kept; the
  download carries on from there and finishes (135 MB from Hugging Face); the hotkey page
  can be tried and says what the pill did ("Inserted 12 words"); Finish completes setup
  and the wizard's process is gone.
- **Captures**: 15 pages in light, dark and contrast, and two at larger text, in
  `docs/research/settings-window/`. Each window was opened without being activated, in the
  corner of the screen, for about two seconds, and read with `PrintWindow`; none took the
  foreground. A window has to be on a screen to be captured: placed off it, `PrintWindow`
  returned a blank page.
- **Tests**: `cargo test` in both packages on Windows, and by CI on all three.

Not exercised:

- **A real contrast theme.** The contrast captures are Cadent's mapping fed Windows' "High
  Contrast Black" colours. Turning a contrast theme on would have changed Mike's screen.
  The mapping from system colours is tested; reading them from a live contrast theme is
  not.
- **A real key.** Recording a chord goes through the tap and needs keys pressed; it is
  tested from the tap's events down, and from the window's keys down, and not end to end.
  The same for Tab on a real screen: the keyboard tests run on the toolkit's testing
  backend.
- **The Windows text-size setting**: the two large-text captures set the scale through
  `CADENT_UI_SCALE`. Reading `TextScaleFactor` is not tested against a changed setting.
- **Copy**, which writes the clipboard: tested to the point of asking the window to copy.
- **The file dialog**, which is a system window.
- **The meter** against a microphone: every window here ran with `CADENT_UI_NO_MIC`.
- **Narrator** or any other screen reader.
- **Linux and macOS**, beyond compiling and passing the tests in CI. No window was opened
  on either.

#### Try it by hand

The copy at `C:\Users\djmik\cadent-bench-scratch\rs-win\try` now has `cadent-settings.exe`
beside `cadent.exe`. Start it as before:

```powershell
& 'C:\Users\djmik\cadent-bench-scratch\rs-win\try\cadent.exe' --data-dir 'C:\Users\djmik\cadent-bench-scratch\rs-win\try\data'
```

Right-click its tray icon for "Settings…", "History…" and "About Cadent…". Starting it a second time with
the same command opens the settings window too. "Run setup wizard" on the General page
opens the wizard. Everything it writes is under `try\data`.

#### Licence

`slint` is offered under GPL-3.0, its royalty-free licence, or a paid one. The royalty-free
licence covers a desktop app at no cost and asks for attribution: an "About Slint" mention
in the app or a notice where it is distributed. Cadent is MIT. Nothing here adds the
attribution; it is a decision to make before this ships, and the toolkit note did not
raise it.

### Fourth slice: the licence, the gaps, and a package

#### `slint`'s licence

Undecided, and Mike's to decide. `docs/research/settings-window-toolkit.md` now sets out the
three options from the texts in the pinned crate. So that the royalty-free one stays open
without more work, the settings window has an **About** page carrying `slint`'s own
`AboutSlint` widget, the Windows tray has "About Cadent…" which opens it, and the package
ships the three licence texts. The entry is not a `tray::Command`: every tray matches those
exhaustively, and adding one here would have stopped the macOS tray compiling, so the
Windows menu raises a named event of the prototype's own. The Linux and macOS trays do not
have the entry yet.

#### Gaps closed

- **The two notices about `config.json`.** A pane says, in a quiet line with no Reload
  button, when a field of its own was edited in the file outside Cadent ("`hotkey_mode`
  there is `hold` and will apply next time you start") and when the file holds a value
  Cadent could not use ("sets `theme` to `sepia`, which isn't valid. Using `system`").
  `config::issues` and `config::differences` find them; the window looks at the file once a
  second. One difference from today: a change made in a window makes the resident process
  read the whole file again, so an outside edit applies then and not only at the next start.
- **The "learned" notification leads to its rule.** Clicking it opens App overrides with the
  rule selected. On Windows; the other trays report no click yet.
- **The history row on the way from release to text.** Today's app writes the row before it
  inserts the text, on purpose: `history.py` says a crash in the middle of inserting must
  never lose a transcript, and the notice after a failed insertion says "the transcript is
  in History". That order is kept. What cost the time was opening the file for the write,
  not the write. The file is now opened when the key goes down, held in write-ahead mode
  with `synchronous = NORMAL`, and closed once the outcome is recorded. Cadent crashing
  cannot lose the row; the machine losing power in the same instant can lose that one row,
  where SQLite's default would not. Today's app reads a write-ahead file as it is.
- **`llama-server` on the CPU.** It kept a second copy of the model in private memory.
  llama.cpp repacks the weights into a layout of its own by default (`--repack`), which
  copies them out of the mapped file. The CPU rung now passes `--no-repack`.
  `--load-mode mmap` alone changed nothing.
- **The downloader retries.** A dropped connection is tried again within the run, asking
  only for what is missing, after 1, 2, 4 and 8 seconds; five tries in a row that bring
  nothing end it. A cancel during a wait is honoured at once, and a failed checksum is not
  fetched again.
- **One pill module.** The X11 pill compiled `platform/win32/paint.rs` by path and repeated
  the Windows pill's layout. The painter is now `src/paint.rs` and the look
  (`Bars`, `Layout`, the glyphs, the themes, `painted`) is `src/pilldraw.rs`, used by both
  with the display's scale as an argument. `platform/x11_pill.rs` keeps its window, its
  fonts and thin wrappers at scale 1.

#### Measured in the fourth slice

| | Before | After |
|---|---|---|
| `llama-server` on the CPU, Qwen3 4B, after six cleanups | 2,364 MiB private, 2,515 MiB commit | 681 MiB private, 828 MiB commit |
| The same, time for a cleanup | 0.88 to 1.61 s over two runs | 0.75 to 1.63 s over two runs; answers identical |
| `history.add`, the write before insertion | 2.8 ms median, 3.4 ms at worst | 0.03 ms median, 0.65 ms at worst |
| Release to text less the engine, in the resident process | 2 to 3 ms | 1 ms |

The CPU figure is beside today's 743 MiB on beast. The history figure is beast's NVMe;
the Linux thread measured 11 to 50 ms for the same write on its machine and is the one to
say what it is there now.

#### A Windows package, built and not installed

`packaging/windows/build.ps1` assembles the directory of files and compiles
`packaging/windows/cadent-rust.iss` to an unsigned installer. Nothing was installed, signed
or published.

`cadent-rust.iss` is `packaging/cadent.iss` with the identity changed and nothing else: the
same per-user install with no prompt for rights, the same optional login task, the same
"stop it before replacing files", the same question about data on uninstall. The identity:

| | Today's Cadent | The Rust preview |
|---|---|---|
| AppId | `{55891DD6-…}` | `{8C0B6C1E-5A0D-4F57-9C1B-6E2F3D7A41B2}` |
| Name | Cadent | Cadent (Rust preview) |
| Install folder | `%LOCALAPPDATA%\Programs\Cadent` | `%LOCALAPPDATA%\Programs\Cadent Rust` |
| Data folder | `%LOCALAPPDATA%\Cadent` | `%LOCALAPPDATA%\Cadent Rust`, compiled in (`CADENT_DATA_NAME`) |
| Executable | `Cadent.exe` | `CadentRust.exe` |
| Login entry | `Cadent` | `Cadent (Rust prototype)` |
| Single instance | its own | `Local\Cadent-rs-single-instance` |

The executable's name matters: today's installer and uninstaller stop `Cadent.exe` by image
name, and image names do not tell upper case from lower, so a `cadent.exe` would have been
killed by them. The preview's uninstaller stops only `CadentRust.exe`; the worker, the
windows and the cleanup server end with it, and `llama-server.exe` is never named, because
other people's programs have that name too.

What is in it:

| Part | Files | Unpacked | In the installer |
|---|---|---|---|
| Resident process (`CadentRust.exe`) | 1 | 3.0 MiB | 1.2 MiB |
| Speech worker (`cadent-speech.exe`, with the engine and Vulkan) | 1 | 52.6 MiB | 7.6 MiB |
| Windows (`cadent-settings.exe`) | 1 | 14.7 MiB | 5.6 MiB |
| `llama-server` (23 of the release's 53 files, and the C++ runtime) | 26 | 58.4 MiB | 12.2 MiB |
| Visual C++ runtime beside the executables | 3 | 0.7 MiB | 0.2 MiB |
| Licences | 578 | 3.2 MiB | under 0.1 MiB |
| **All of it** | **610** | **132.6 MiB** | **28.4 MiB installer** |

Today's v0.8.0 installer is 107 MB. The per-part installer figures are each part compressed
alone; the installer compresses them together and adds Setup itself.

What the installer would write, read from the script and not from running it: the 610
files under `%LOCALAPPDATA%\Programs\Cadent Rust` with its uninstaller; a Start menu
shortcut, "Cadent (Rust preview)"; its own uninstall entry under the user's registry; and,
only if the task is ticked, the `Cadent (Rust prototype)` value under the user's `Run` key.
On first run the app makes `%LOCALAPPDATA%\Cadent Rust`.

**Models.** None ships, as today. The speech model downloads at first run through the
wizard (475 MB, or 135 MB for the small row), and the cleanup model when cleanup is first
switched on (2.5 GB for the default row).

The assembled directory was run in place on a scratch data directory: `CadentRust.exe`
found the worker and the windows beside it, dictated, opened the settings window and left
nothing running, and the trimmed `llama-server` started.

Found while packaging, and not solved:

- **The speech worker needs the Vulkan loader.** `cadent-speech.exe` imports
  `vulkan-1.dll`. Graphics drivers install it, so a PC with a working GPU driver has it; a
  PC or VM without one cannot start the worker at all, CPU rung included. Shipping the
  loader beside the worker (it is Apache-2.0) or loading it only when the GPU rung is tried
  would fix it. Neither is done, and beast cannot show the failure.
- **The licence folder is generous.** `crate_licenses.py` walks `cargo metadata`, which
  lists a crate when any feature could pull it in, so 326 crates are named where fewer are
  linked. 16 of them ship no licence file of their own in their source, `accesskit` among
  them; their licence is named in `CRATES.txt` and their text would have to be added by
  hand.
- **The version is 0.0.0** and the mark is today's.

#### What a beta beside the Python app would need (a proposal)

None of this was touched: the release, signing, Store and tag workflows are as they were.

1. **A build job.** `build-installer.yml`'s shape with three steps replaced: build `rust/`
   with the `vulkan` feature in place of PyInstaller (the runner needs the Vulkan SDK, which
   `rust.yml` avoids today by building without it); fetch a pinned llama.cpp release and
   check its hash; run `packaging/windows/build.ps1`.
2. **Signing as today**, on both sides of Inno Setup: the three executables and the
   `llama-server` files before, the installer after. `scripts/sign_windows.py` takes paths
   and would not need changing. Until it is signed the installer gets SmartScreen's warning.
3. **A version.** The crates say 0.0.0. A beta needs one that the release PR can bump, and
   a decision on whether it follows the Python app's numbers or has its own line.
4. **Its own channel.** A pre-release on GitHub and its own R2 path, never the Store
   submission URL: the Store entry is the Python app's, and this is a different AppId.
5. **A tag that cannot be mistaken** for the Python app's `v*`, which triggers today's
   build: `rust-v*`, say, with `tag-release.yml` and `build-installer.yml` left matching
   only `v*`.
6. **The Vulkan loader and the licence texts** above, settled first.
7. **`slint`'s licence decided**, and if it is the royalty-free one, "About Cadent…" in the
   Linux and macOS trays.
8. **A way across.** The preview has its own data folder, so a tester starts empty. Whether
   it should offer to copy `config.json`, the vocabulary, snippets and history from an
   installed Cadent is a product decision; nothing reads that folder now.

#### Run live on beast, once the foreground was free

The Windows Security prompt that held beast's foreground through the second and third
slices was gone. `bench/win/live2.ps1` ran the checks it had blocked, into windows it opened
itself and no others, with the prototype's own chords (Ctrl+Alt+F9, F10 and F8) so that a
Cadent on Ctrl+Win was not set off. It waits until nobody has touched the machine for two
minutes, checks that its own window has the focus immediately before each send, and stops
sending if anybody else touches the machine; three attempts were turned away by that rule
before one ran through. The clipboard was saved first and put back last.

Ran, and passed (15 checks):

- **Both chords through the real keyboard hook.** Holding Ctrl+Alt+F9 and letting go typed
  the transcript into the text box; a tap of Ctrl+Alt+F10 turned cleanup on and a second
  turned it off.
- **Typing**, including accents, a dash, CJK and an emoji, whole.
- **Paste with the clipboard restored**: a rule that says paste pasted, and the clipboard
  held what it held before.
- **A rule learned from a typing failure**: typing was made to come up short
  (`CADENT_TEST_TYPING_FAILS`, since the text box itself takes typed keys), the paste
  landed, the rule was written as learned, and the next dictation pasted at once.
- **The "learned" notification's click** opens App overrides on that rule. The click was
  raised as the event the tray raises for one, not made on the notification.
- **Tab on a live screen**: on the Hotkeys page it visits the sidebar, the dictation
  hotkey, the mode, the cleanup hotkey, "Tell left from right" and the minimum hold, in
  that order, and comes round.
- **Recording a chord end to end**: the button listened, Ctrl+Alt+F8 was pressed, and the
  chord was written to `config.json` and bound by the resident process without a restart.
- **The file dialog**: "Choose a file…" opened the system dialog, owned by the settings
  window; closing it changed nothing.
- **Copy in the history window** put the dictation on the clipboard.

Still not run live:

- **A notification on screen.** One was sent (cleanup on) with notifications enabled for
  that run, and none could be found through UI Automation. Whether it showed, with
  do-not-disturb or notification settings in the way, is not known.
- **A real typing failure**, in an app that swallows synthetic keys: the failure was the
  test switch's.
- **Choosing a file in the dialog**, which would mean input into a system window.
- A contrast theme, the text-size setting and a screen reader, which stay off limits.

### Fifth slice: what stood between the draft and a beta

`slint`'s licence is where the fourth slice left it: nothing chosen. The parity audit and
the write-up on bringing settings over are in `docs/research/rust-parity.md`.

#### Starting without a graphics driver

`cadent-speech.exe` imported `vulkan-1.dll`, so Windows would not start it on a PC that
lacks the file, processor rung included. It is now delay-loaded: `build.rs` passes
`/DELAYLOAD:vulkan-1.dll` for the worker, and `platform/win32/delayload.rs` answers the
linker's two hooks. When the library cannot be loaded, every Vulkan function is stood in
for by one that returns `VK_ERROR_INITIALIZATION_FAILED`, the GPU rung fails as an
ordinary rung does, and the ladder goes on to the processor.

Shown on beast, with nothing on the system changed:

- **The import table** (`python bench/win/imports.py <exe>`). Before: `vulkan-1.dll`
  among the libraries needed to start. After: 30 libraries needed to start, none of them
  Vulkan's, and `vulkan-1.dll` alone under "loaded on first use". The same listing is
  printed by CI's package job for the executable it builds.
- **A run as built**: the worker loaded `vulkan-1.dll` and the NVIDIA driver, reported
  "on Vulkan0 (NVIDIA GeForce RTX 4090)", and a dictation took 95 ms in the engine.
- **A run with `CADENT_TEST_NO_VULKAN=1`**, which makes the hook refuse the library before
  Windows is asked for it: no Vulkan module in the worker (its module list was read),
  the log says the GPU did not come up and then "on CPU (13th Gen Intel…)", and the same
  dictation gave the same text in 160 ms. One run each, the engine's own figure from the
  log.

What that proves: the worker no longer needs the file to start, and when no Vulkan call
can succeed it reaches the processor and dictates. What it does not prove: what the real
Windows loader does on a PC where the file is absent. There the failure arrives through
the other hook (`on_failure`), which two unit tests cover and no run has reached. Nor
does it cover `llama-server`, whose `ggml-vulkan.dll` is loaded by llama.cpp's own code.
Only a PC or VM with no graphics driver can show either.

#### Third-party notices

`packaging/notices.py <out> --target <triple>` writes the whole licence folder, for any
of the three systems. It asks `cargo tree` for the crates linked for that target and
feature set, with build dependencies and procedural macros left out, and copies each
crate's licence files from its source at any depth, which brings transcribe.cpp's ggml,
miniz and Silero VAD texts and Slint's three licences. `--cargo-arg` passes feature flags
through (`--cargo-arg=--features=cadent/metal`), `--llama-server <dir>` adds llama.cpp's
texts, and `--msvc-runtime` adds a notice for Microsoft's runtime. A crate with no text
anywhere fails the run.

For Windows: 221 crates, where the fourth slice's script named 326 (it listed every crate
any feature could pull in). 210 ship their own text. Eleven ship none, and theirs were
fetched by hand from each project's repository into `packaging/licenses/supplied/`:
`accesskit`, `accesskit_consumer`, `accesskit_windows`, `accesskit_winit`,
`clipboard-win`, `dasp_sample`, `lyon_algorithms`, `lyon_extra`, `lyon_geom`, `lyon_path`
and `taffy`. So were three of llama.cpp's: its `LICENSE`, and the nlohmann/json and
shaderc texts from its `licenses/` folder at tag b13842; the release itself ships only
the OpenMP runtime's. `supplied/SOURCES.md` lists each with where it came from, and goes
into the package. The crate texts came from each project's main branch, not the tag of
the pinned version; nobody has compared them byte for byte. The Visual C++ runtime's
notice is written by the script and points at Microsoft's terms, which is not the same
as shipping their text.

The licence folder is 421 files and 2.2 MiB, from 578 and 3.2.

#### The notification

Why none could be found: on beast, at the time of the test, no tray balloon is shown for
any program. What was checked, reading only:

- Cadent's call succeeded: `Shell_NotifyIcon` returned true for the notification.
- Windows said it was accepting them: `SHQueryUserNotificationState` gave
  `QUNS_ACCEPTS_NOTIFICATIONS`, do-not-disturb was off, and no screen saver or lock was up.
- Nothing in the user's notification settings switches them off as a whole.
- A notification from the prototype made no new top-level window and no text that UI
  Automation could find.
- **So did one from a plain PowerShell script** (`NotifyIcon.ShowBalloonTip`), which is
  not Cadent's code at all; and the corner of the screen where they appear did not change
  by one pixel in the seconds after. Only the share of changed pixels was kept; no
  picture of the screen was saved.

So it is the machine's state and not the prototype's code, and the cause was not found.
Windows files a tray notification from a program with no identity of its own under a name
it makes up from the program's path (`NotifyIconGeneratedAumid_…`), and its settings
list had 32 such names, two of them switched off, none of which can be matched to a
program from outside. A person looking at Settings, Notifications would see it at once.

What an installer can provide, and now does: an identity. `cadent-rust.iss` gives the
Start menu shortcut the AppUserModelID `MikeAllison.Cadent.RustPreview`, and a build made
by `build.ps1` is compiled with the same id (`CADENT_APP_USER_MODEL_ID`) and claims it at
start with `SetCurrentProcessExplicitAppUserModelID`. Its notifications would then be
filed under "Cadent (Rust preview)" with a switch of their own. **Not verified**: it
needs the shortcut, so it needs an install, and nothing was installed. A build with no
installer names no identity and behaves as before.

On beast, for this: two prototype notifications and three from the script were sent,
each with a tray icon that was there for a few seconds; the notification settings in the
user's registry and Windows' notification database were read, names and counts only.

#### Bringing settings over

`cadent-speech bring-over --from FOLDER [--apply]`. Nothing calls it. The routes, the
recommendation and the test against a folder made by today's storage code are in
`docs/research/rust-parity.md`.

#### The package job

`.github/workflows/rust.yml` has a second job, `package`, a matrix with one row per
system. The Windows row fetches the Vulkan SDK (1.4.370.0), llama.cpp's release (b13842)
and Inno Setup (7.1.1, as `build-installer.yml` pins it), each checked against a pinned
SHA-256, runs `packaging/windows/build.ps1`, prints the worker's import table, and
uploads the unsigned installer as an artifact of the run, kept 14 days. No release, tag,
signing, secret or publishing step. The macOS and Linux rows go in that job's `include`
list, with their steps under `if: matrix.system == '...'` and the files to upload named in
the row's `files`.

### Sixth slice: the rest of the port

Mike, on the fifth slice's list of gaps: "just finish the port. I don't want garbage
estimates". So the list is gone. Every Windows cell of `docs/research/rust-parity.md` is
now present with its test, left out for a reason the row gives, or waiting for a person.

`slint`'s licence is settled as the royalty-free one, met by the About page; the sentence
it rests on and the reading of it are in `docs/research/settings-window-toolkit.md`.

#### Built

- **Parakeet v3, today's multilingual row.** `models::SPEECH_MULTILINGUAL`, 485 MB, with
  its commit and SHA-256 pinned like the others; chosen by today's id,
  `parakeet-tdt-0.6b-v3`, so a config either app wrote means it. The engine was asked for
  English on every run; now it is asked for English only by a model that hears one
  language, and a model of several is left to tell which is spoken, as today's v3 is. The
  row is in the catalogue, so the settings pane and the wizard list it and download it. It
  is never the recommended row.
- **Spoken alerts.** `settings/src/announce.rs`. Today's windows raise an alert when a
  wizard page turns, a setting is changed that restarts something, a download starts, is
  stopped or ends, an undo is offered, a chord cannot be recorded, an app already has a
  rule, and a permission arrives. Each window names those texts and the new ones are put on
  one text in the window that is a live region, which the system's accessibility API
  announces when it changes. A download's running total is never said.
- **The pill fades and changes width.** `pill::Motion`, shared: 100 ms in, 180 ms out,
  150 ms to a new width, recording there at once, and everything at once when the system's
  animations are off. The Windows pill draws through it and follows "Show animations in
  Windows". The macOS and Linux pills do not call it yet.
- **The chord before setup is finished says so**, in today's words. The resident process
  returned without a word; found while looking for the evidence for that row.
- **One version.** The About page showed the crate's version already; the Windows package
  now takes the same number from `rust/Cargo.toml` unless given one.

#### Found to be there already, and given a test

- **A vocabulary or snippets file edited elsewhere.** The window looks at its files once a
  second and the pane is drawn from the file, so the edit shows. The fifth slice's audit
  called this missing; it was not.
- **Terms hint the engine.** The audit doubted that Parakeet used them. The pinned engine
  biases its Parakeet decoder towards the terms it is given, and has no limit on how many,
  so today's "N terms past the hint budget" note has nothing to count here.
- **Full speed.** A test reads the setting back from Windows after the call.

#### Measured and run on beast

Everything on scratch data directories; nothing typed, clicked or pasted.

| What | Result | How |
|---|---|---|
| v3 downloaded by the app's own downloader | 485,425,504 bytes in 5 min 21 s, checksum passed | `cadent-speech fetch`, timed by the shell, once |
| v3 on Vulkan, six clips of 2.6 to 3.5 s | 0.025 to 0.039 s each; the 11 s clip 0.065 s | `cadent-speech bench`, median of 5 |
| v3 on the processor, the same clips | 0.095 to 0.143 s; the 11 s clip 0.315 s | the same, `--rung cpu` |
| v2 on Vulkan, the same clips | 0.022 to 0.032 s; the 11 s clip 0.046 s | the same |
| v3, ready from a cold start | 0.79 s on Vulkan, 0.38 s on the processor | the worker's own log line, once each |
| Spanish and French | v3 wrote all five clips correctly; v2 wrote none of them correctly | three Spanish and two French phrases from Wikimedia Commons, CC0 |
| English | v3 and v2 wrote both clips with the same words | `03.wav` and `jfk.wav` |
| An alert on the wizard | "Step 2 of 5 — Microphone & basics" after Next, "Step 1 of 5 — Welcome to Cadent" after Back | `bench/win/alerts.ps1`: UI Automation's LiveRegionChanged event on the window; the buttons used through their Invoke pattern |
| An alert in Settings | "Removed “Kubernetes”." after Remove | the same |
| A file edited by another program | in the window's UI Automation tree 1,039 ms later | written by a script, tree polled every 100 ms, once |
| The pill coming in | 47 to 62 ms from its first visible step to full, through one step between | `bench/win/fade.ps1`: one screen pixel inside the pill, read about every 20 ms, three runs |
| The pill going | 140 to 157 ms through three steps | the same |
| The recording limit | the notice 2,031 ms after the chord went down, with the limit at 2 s | `bench/win/edges.ps1`, once |
| The installer | 28.4 MiB, unsigned, 453 files inside | `packaging/windows/build.ps1`; compiled, never run |

The pill's frames are 33 ms apart, so a 100 ms fade is three steps and the reading starts
at the first one that can be seen.

#### Not verified

- **No screen reader has spoken an alert.** The event Narrator listens for is raised, with
  the right words. Whether Narrator, VoiceOver and Orca say them, and say them well, is
  for a person.
- **v3 on a Mac or on Linux.** It is shared code and the same kind of file as v2.
- **v3 in a language other than Spanish and French**, and its accuracy against today's
  ONNX build of the same model: five short phrases are not a measure.
- **The vocabulary's effect on a transcript.** The terms reach an engine that uses them;
  no clip was run with and without.
- **The pill with "Show animations in Windows" off**, which is a system setting: tested
  as data only.
- **The alert for a setting that restarts something** was not raised on a live window: it
  needs a drop-down changed, which the script did not do. It is unit-tested.
- **CI's package job with Inno Setup 7** against the installer script: it passed on the
  fifth slice's head; this slice's head is in the report.

#### Shared code this slice changed

- `src/models.rs`: `SPEECH_MULTILINGUAL`, `SPEECH`, `is_multilingual`; `speech_plan` and
  `known` take the third row.
- `src/speech/runtime.rs`: `language_for`; the language asked for follows the model.
- `src/pill.rs`: `Motion` and its three durations. `src/pilldraw.rs`: `Layout::at_width`.
- `src/resident.rs`: the notice in `start` when setup is owed.
- `settings/src/announce.rs`, new; `main.rs` (the event loop says what is new),
  `settings.rs`, `wizard.rs`, `download.rs`, `panes/{hotkeys,vocab,overrides}.rs` (each
  names its alerts), `catalog.rs` (the third row), `ui/app.slint` (the live region).
- `packaging/notices.py`: the package's licence README names the licence `slint` is used
  under.
- `.github/workflows/rust.yml`: the Windows row no longer passes a version.
- Windows only: `platform/win32/overlay.rs`, `shell.rs`, `mod.rs` (a test),
  `packaging/windows/build.ps1`.

Nothing under `platform/darwin`, `tray/darwin.rs` or the Linux adapters.

What the other two have to wire: the pill's motion. `pill::Motion::show` and `hide` when
the frame changes, `advance` on each tick, drawing at `opacity()` and `width()` through
`Layout::at_width`, with the platform's reduce-motion setting passed as `animate`.
Everything else arrives through shared code.

### After the sixth slice: two things found on Linux, looked at on Windows

- **A cleanup that dropped a clause.** Reproduced on beast with the same model on the
  processor: `jfk.wav` came out 66 characters long where 108 were heard, four runs of four
  (`bench/win/guard.ps1`). Today's guard, called on the two strings, accepts it as well,
  and the Rust guard is the same rule, now held to it on this pair too. Today's own
  runtime, given the same model and sentence, wrote the sentence unchanged. Nothing was
  changed; the case, both outputs and the numbers are in `docs/research/rust-parity.md`
  for Mike to decide whether today's rule should be stricter.
- **The focus ring.** The Linux thread gave `Ring` its control's size. Captured on Windows
  before and after that change, by Tab into the settings window, in light and dark
  (`bench/win/ring.ps1`): before it, Windows too drew the ring as a dot in the middle of a
  button, a combo box and a text field; after it, a whole ring round each. The sidebar's ring, which names its own size, is the same pixel for
  pixel. So the change fixed Windows as well, and nothing more was needed. The earlier
  Windows captures never showed it because every one was taken with the window not
  active, where nothing has the keyboard. The pictures are
  `docs/research/settings-window/focus-ring-before-after-light.png`, `-dark.png` and
  `focus-ring-now.png`.

### Two decisions, 2027-01-01: the cleanup floor and settings that come across

Both are written up in full in `docs/research/rust-parity.md`.

- **"let's raise the floor, but allow a setting for it."** A cleanup must now keep 70% of
  what was said, where what was said leaves out filler words and a word said twice
  running; below that it is set aside and the words go in as spoken. The setting is
  `cleanup_min_kept` in `config.json`, and "Cleanup must keep at least" on Speech &
  cleanup. The default is from a table of what each candidate floor refuses among 105
  pairs, 95 of them written by four cleanup models on beast
  (`bench/guard_floor.py`, `bench/guard-pairs.json`): from 0.65 to 0.75 it refuses six
  cleanups that lost something and none that did not. A floor on the plain word count,
  which is what today's is, cannot do that at any value. At 0.4 the guard is today's.
  Run on beast (`bench/win/guard.ps1`): the clip that lost a clause came out whole, with
  the log saying the guard set the answer aside at 0.62 against 0.70; after the settings
  window set 40% the next dictation in the same run took the shorter text.
- **"I think we should migrate the existing settings every time without user input."**
  Read as every user, no prompt, once. At its first start the app brings `config.json`,
  the vocabulary, the snippets and the history from today's Cadent folder, which it only
  reads, and never does it again. Start at login, `paused` and the models are not
  brought. A run on a data folder of its own never looks for today's folder. Run on beast
  in scratch (`bench/win/arrive.ps1`) against a folder made by today's storage code; the
  real folder was not read.
- **One run went wrong and was not explained.** Opening the Speech & cleanup page for a
  capture, the settings window's process was gone before its accessibility tree could be
  read, once; six runs of the same command after it were fine.

### The microphone on Windows, after settings come across

Two things the other systems found, looked at here.

**What today's app stores.** The name the person picked, as a string, from PortAudio's
list of input devices across every host API at once (`Recorder.list_devices`, sorted and
de-duplicated). On beast that is 22 names for what Windows calls three microphones: the
Windows name in full from WASAPI and DirectSound, the same name cut to 31 characters by
the MME list, a name of the driver's own from the kernel-streaming list, and the two
entries that mean "whatever Windows is using" ("Microsoft Sound Mapper - Input",
"Primary Sound Capture Driver"). This app lists WASAPI's three names, in full.

**What matched and what did not.** A full name is the same name here. A name cut to 31
characters matched nothing, so a setting brought across fell back to the default
microphone without a word. A kernel-streaming name matches nothing either.

**What was changed.** At the first start (`platform/win32/microphone.rs`, behind the seam
the Linux thread made in `bring_over.rs`), the stored name is looked for among the
microphones this app lists, and then among every microphone Windows knows of on the PC,
connected or not. Windows keeps that longer list, with the names this app would use, and
the audio library this app lists devices with leaves the absent ones out, so Windows is
asked directly (`known_microphones`).

- A name that is listed is kept as it is.
- A name cut to 31 characters becomes the one microphone that begins with it: one that is
  connected if there is one, else one Windows knows. If two begin with it, none is
  guessed and the default is used.
- **A microphone that is not connected is kept**, as today's app and the Mac keep it,
  under the name it will be listed by when it returns. The default one records until
  then. The first version of this step replaced it with the default, so a headset left
  unplugged at the first start lost its setting for good.
- The two "whatever Windows is using" names, and a name Windows does not know at all,
  become the default. A kernel-streaming name is one of those: it has the same shape as
  a real name, and not being known to Windows is what tells it apart. So is a device the
  PC has forgotten, which cannot be completed or recognised later; the notice says the
  default is used.

Each is said in the notice. A microphone the arrival notice has just said is not
connected is not said again at the first dictation.

**On beast** (`bench/win/mic.ps1`, scratch folders, today's names taken from today's own
listing code without starting today's app):

- "Microphone (2- USB Audio CODEC " (31 characters, as the MME list has it), stored by
  today's `ConfigStore`, came across as "Microphone (2- USB Audio CODEC )", the notice
  said so, and the next recording was from that device, which is not the default one.
- "Microphone (Realtek HD Audio Mic input)", a kernel-streaming name, became the
  default and the notice said it was not found here.
- "Headset (LE_WH-1000XM3 Hands-Free)", one of 18 microphones Windows knows on beast
  that are not connected: it stayed the chosen microphone in `config.json`, the default
  one recorded both dictations, and one notice named it. On a later start of the same
  folder it was said once again and not at the second dictation. The notice at a
  dictation is the macOS thread's, in shared code; it works here unchanged.

**A microphone Windows will not let the app hear.** Windows has no prompt for a desktop
program: one switch in Settings, "Let desktop apps access your microphone", covers them
all. What a program gets when it is off is not documented where it could be found.
Microsoft's page on desktop apps and privacy says only that some desktop apps may not be
affected. A WebRTC bug report has `IAudioClient::Initialize` refusing with access denied
when microphone access is off; a troubleshooting guide says desktop programs simply go
quiet. So both are handled, and neither could be tried, since the switch is Mike's:

- **A refusal at open.** Until now a microphone that would not open ended the dictation
  with nothing said, on every system; today's app shows "Dictation failed". Now the pill
  fails and a notice says "The microphone could not be opened (reason). Nothing was
  recorded.", and on Windows where the switch is. `CADENT_TEST_MIC_WILL_NOT_OPEN` stands
  in for the refusal.
- **Silence.** A recording that is nothing but zeros now fails the pill on Windows as it
  does on a Mac, with words of its own: it may be muted, or Windows may be keeping desktop
  apps from it, and where. Today's app says nothing here. A clip of zeros stands in.

**Also found: CI was hiding a failing test on Windows.** `rust.yml`'s Test step runs two
commands, and on Windows they ran under PowerShell, which reports only the last one's
result. A test the Linux thread added failed on Windows (a path that is absolute on Linux
and not on Windows) and the job stayed green on `3414ab6`. The steps now run under bash on
every system, which stops at the first failure, and the test uses a path that is absolute
where it runs.

## macOS

The third platform layer, behind the same traits: the same resident process does the
dictation loop on macOS. The sections above are the Linux and Windows prototypes and are
unchanged. The measurements were first taken with the Mac's screen locked. It was then
unlocked: the checks that need a window in front were run into a window the test opened, and
the measurements were taken again. The microphone was granted after that and is used in the
fourth and sixth slices. The sixth slice, at the end of this section, is where the macOS
column of `docs/research/rust-parity.md` was finished and where the by-hand list is.

### What is here

| Part | How | File |
|---|---|---|
| Tray | An `NSStatusItem` with today's menu in today's order, with ticks for cleanup, pause and start at login. The mark is handed over as a template image built from the same silhouettes, so the menu bar picks the ink (ADR 0006). A click opens the menu | `src/platform/darwin/shell.rs`, `src/tray/darwin.rs` |
| Hotkey | A listen-only `CGEventTap` on a thread of its own. Sided modifiers from flags-changed events; Cadent's own events and other programs' ignored; switched back on if macOS disables it | `src/platform/darwin/input.rs` |
| Capture | `cpal` on CoreAudio. `src/audio.rs` is unchanged but for a line that reads the default device | `src/audio.rs` |
| Speech | The same worker and protocol, Metal then the CPU | `src/speech/` |
| Paste | `NSPasteboard` with the `org.nspasteboard.TransientType` marker, Cmd+V, settle, then a text-only restore if the change count has not moved | `src/platform/darwin/pasteboard.rs`, `input.rs` |
| Typing | `CGEventKeyboardSetUnicodeString`, 20 UTF-16 units an event, never splitting a pair. Reached only by an override or `injection_method` (ADR 0001) | `src/platform/darwin/input.rs` |
| App identity | The frontmost app's bundle identifier, then its executable's name (ADR 0004) | `src/platform/darwin/focus.rs` |
| Permission | `AXIsProcessTrusted` is the one check (ADR 0002). The tap is made only once it is true, the tray says so within 2 s of a change, and the menu opens System Settings (ADR 0012) | `focus.rs`, `input.rs` |
| Secure input | A password field in front turns a dictation into notify-only and names the app | `src/platform/darwin/focus.rs` |
| Pill | A borderless, non-activating `NSPanel` at the status level that ignores the mouse, painting today's pill to today's measurements: the mode's glyph, a level meter that follows the microphone and sweeps while waiting, labels cut to fit, two themes, the user's placement, and today's fade | `src/platform/darwin/overlay.rs` on the shared `src/pilldraw.rs` and `pill::Motion` |
| Cleanup child | `llama-server` is ended with the resident process by a leash: a copy of the executable holding a pipe that closes when the resident process ends, however it ends | `src/platform/darwin/leash.rs` |
| One at a time | `flock` on `cadent-rs.lock` in the data directory. A second launch sends the first `SIGINFO` and leaves | `src/platform/darwin/login.rs` |
| Start at login | A LaunchAgent named `com.mikeallisonjs.cadent-rs`, `RunAtLoad` and no `KeepAlive`, carrying `--data-dir` | `src/platform/darwin/login.rs` |
| App picker | The apps with a Dock icon, by name, with the identity an override is keyed by (ADR 0004) | `src/platform/darwin/focus.rs` |

AppKit is the only UI code in the process, and it is the system's. The resident executable
loads AppKit, CoreGraphics, ApplicationServices, Carbon and the two audio frameworks, and
neither Metal nor the engine.

Decisions made here:

- **Keys.** They still cross the seam as X keysyms, and macOS translates at its edge, as
  Windows does. A chord's letters and digits are positions on an ANSI keyboard
  (`DARWIN_KEYCODES`): `v` is the key that types V on a US layout. That is what today's
  adapter does, and it is why Cmd+V pastes on any layout whose V is in that place.
- **The main thread.** AppKit owns it. `platform::host` runs the resident loop on a thread
  beside it on macOS and on the caller's thread everywhere else.
- **No per-length warm-up on Metal.** Metal builds its whole shader library when the backend
  starts, so the four silences the Vulkan platforms run cost 0.36 s a launch for nothing.
  macOS proves the device with one.
- **A third process holds the cleanup child's leash.** macOS has no job object and no
  parent-death signal, and a process killed outright runs nothing. So `adopt_child` starts
  `cadent hold-leash <pid>`, which reads a pipe only the resident process holds and kills
  the child when it closes. It names the child by pid and start time, so a pid that has been
  used again is never killed. It costs 1.6 MiB while cleanup is on. The child is always
  killed, never asked to quit: llama.cpp aborts in its own teardown with a Metal model open.
- **Names of the prototype's own.** The lock file, the LaunchAgent's label and the leash
  are not today's, so an installed Cadent is neither shut out nor overwritten.
- **The pill is the shared one.** Its arithmetic was first written out a second time here.
  Since the sixth slice `pilldraw` paints it, as on Windows and X11, and AppKit draws only
  the label's letters and shows the pixels.
- **The worker closes its model on every exit path it can.** Told to unload, on a closed
  pipe (the resident process killed), and on `SIGTERM` or `SIGHUP`, where a thread waits for
  a run in flight, closes the model and exits. A worker stuck for 5 s leaves by `_exit`,
  which runs no teardown.

### What shared code changed, and why

- `platform/mod.rs`: `host` runs the resident loop beside AppKit's main thread. `helper`
  is new: a platform's work in a copy of the executable, asked for first in both mains;
  only macOS answers it, with the leash. `adopt_child`, `autostart`, `single_instance` and
  `raise_running` have macOS branches. `PASTE_CHORD` is Cmd+V on macOS, and
  `Capabilities.health_poll` is 2 s there, where a grant can come and go.
- `audio.rs`: the recorder numbers its dictations, and a release waits at most 1.5 s for a
  microphone that has not opened. That is every OS's code now, and changes nothing where an
  open takes less. `default_input` reads the default device without opening it.
- `resident.rs`: `run` hands its loop to `host`. Under `CADENT_TEST_SIGNALS`, `SIGWINCH`,
  `SIGURG` and `SIGIO` stand in for the tray's cleanup, pause and login items on unix, as
  Windows' named events do. On macOS `SIGINFO` is a second launch asking to be shown.
  `Event::Show` is allowed to go unused on Linux, where nothing raises it yet.
- `tray.rs`: `View::pause_label` is Linux's alone; it was unused on macOS as on Windows.
- `main.rs`, `bin/cadent-speech.rs`: the call to `helper`, and the macOS test drivers.
- `keys.rs`, `config.rs`: the macOS key codes and data directory.
- `speech/mod.rs`: on macOS the worker's threads are the chip's performance cores.
- `speech/session.rs`: one warm-up length on macOS. Linux and Windows keep four.
- `speech/worker.rs`: the runtime is behind a mutex; the signal thread is macOS's alone.
- `speech/runtime.rs`, `bench.rs`: `bench --engine-env NAME=VALUE`.
- `Cargo.toml`: a `metal` feature and the macOS dependencies. `build.rs` acts on macOS only.

Linux and Windows are built by the `rust` workflow now, which is how the two lint failures
above were found. Nothing here was run on either.

### Build

Needs Rust 1.82 or later, CMake and the Xcode command-line tools. No Vulkan SDK.

```sh
cd rust
cargo build --release --workspace --no-default-features --features metal   # with cadent-settings
cargo test --release --no-default-features --features metal                # 166 tests, one more with --ignored
cargo test --release --no-default-features --features metal -- --ignored   # writes the real pasteboard, and puts it back
```

The default feature is still `vulkan`, which does not build on macOS, so the two flags are
needed. `cadent` is 2.8 MiB and `cadent-speech` 14.2 MiB, with the shared modules that
arrived after this layer; before them they were 1.0 and 9.7 MiB.

### Run

Put the model file in `~/Library/Application Support/Cadent/models/transcribe-cpp/`, or name
one by its full path in `stt_model`, and run `cadent` with `cadent-speech` beside it. To keep
it away from an installed Cadent's data, set `CADENT_DATA_DIR` to a scratch directory holding
a `config.json`.

Two grants, both given to the app that started the process (a terminal, here T3 Code),
because the executable is not in a bundle:

- **Accessibility**, for the event tap and for Cmd+V. System Settings, Privacy & Security,
  Accessibility. Without it the tray shows the attention mark and offers the settings page,
  and no tap is made.
- **Microphone.** macOS asks at the first dictation. While the prompt is unanswered each
  dictation is given up 1.5 s after its release, and the tray and quit go on working.

Cleanup needs llama.cpp's own `llama-server` in a `llama-server` folder beside the
executable, or where `CADENT_LLAMA_SERVER` says. The bench used the project's published
`llama-b13842-bin-macos-arm64.tar.gz` as it comes, Metal included.

Test drivers added with macOS, besides the switches in the tables above:

| Argument | Effect |
|---|---|
| `cadent permissions` | The grants as macOS sees this process, whether the screen is locked, the app in front and the default microphone. Asks for nothing |
| `cadent text-target <log> <lifetime-s> <idle-s>` | A window with one text box that writes down what arrives. Comes to the front only if nobody has moved the pointer for `idle-s`, or pressed a key for 3 s |
| `cadent press-keys <combo> <ms> <pid>` | Hold a chord as a keyboard would, only while `pid` is the app in front. Lets go at once if it is not |
| `cadent shown-check [<dir>]` | Put up the status item and the pill with no dictation and print where each is and whether it is on screen with nothing over it. With a directory, save each view's own drawing there |
| `cadent clipboard types`, `save <file>`, `restore <file>`, `clear` | The kinds of data on the clipboard, never the data; every item and kind written to a file and put back from it, which is how the live script leaves the clipboard as it found it |
| `cadent idle-seconds`, `pointer-idle-seconds` | Seconds since the last key or pointer event, and since the last pointer event alone |
| `cadent hold-leash <pid>` | Not a test driver: the leash holder, started by the resident process |
| `CADENT_LAUNCH_AGENTS_DIR` | Where Start at login writes its agent, in place of `~/Library/LaunchAgents`. The bench always sets it |
| `SIGWINCH`, `SIGURG`, `SIGIO` | Under `CADENT_TEST_SIGNALS`: the tray's cleanup, pause and login items |
| `CADENT_LOG_POSTED_KEYS` | Log the key events another program posted, and whether the tap ignored them. A person's keys are never logged |

`SIGUSR1` and `SIGUSR2` stand in for the hotkey under `CADENT_TEST_SIGNALS`, as on Linux.

### Measured

On agentx: MacBook Pro, Apple M1 Max (8 performance and 2 efficiency cores), 32 GB, macOS
27.3.1 (26C91), on mains power. Parakeet v2 Q4_K_M throughout, 8 threads on the CPU. The load
average was 1.2 to 2.8 from other work on the machine. Scripts are in `bench/mac/`; they read
`data-<name>/config.json`, `audio/` and `target/release/` under `CADENT_SCRATCH`. Sections 1
to 3 were taken with the screen locked and taken again with it unlocked; the two agree, and
the tables hold the locked-screen figures with the unlocked ones beside or below. Every run
but `live.sh`
had `injection_method` `notify-only` and `CADENT_ONLY_APP` set, so nothing was inserted
anywhere, and a clip stood in for the microphone.

#### 1. Idle memory, worker unloaded

Physical footprint is what Activity Monitor calls Memory (`proc_pid_rusage`); resident size
also counts shared library pages. Sampled every 10 s for 130 s (`bench/mac/bar1.sh`). The
resident process loads the model at launch, so "before" is after that load and its unload.

| | Footprint | Resident | CPU |
|---|---|---|---|
| Before any dictation | **13.1 MiB** | 44.7 | 0.020% of one core |
| After a dictation from a clip | **14.8 MiB** | 46.6 | 0.019% |
| The same code as **one** executable, before a dictation | 12.7 MiB | 44.6 | 0.019% |
| One executable, after a dictation | 14.5 MiB | 46.5 | 0.019% |
| Screen unlocked: before, then after a dictation | 12.9, then 14.8 MiB | 44.4, 46.4 | 0.023% |
| After the rebase onto the shared modules, unlocked: before, then after | 13.0, then 14.9 MiB | 45.6, 47.6 | 0.053% |
| With pipeline, history, cleanup and the windows' host (`fab48d9`): before, then after | 13.0, then 15.4 MiB | 45.7, 49.1 | 0.048%, 0.041% |
| Today's app | not measured | | |

Every sample in a run was the same to 0.1 MiB. Of the 13 MiB, 7.5 is the heap of a process
that has started AppKit and the rest is mostly its data pages; the Rust code's own share
was not separated. The CPU is the 2 s grant
check. One executable costs nothing here, because the engine's pages are never touched and
macOS does not charge a process for them. Today's app was not run: it is not installed, and
from source it would have put its own windows and hotkey on this desktop.

#### 2. Hotkey release to text

Seconds, median of 7 after one discarded run, 4.5 s apart (`bench/mac/bar2.sh`). Release is
the stop action reaching the loop; text is the transcript in hand. The clip is the capture
and the stop action came from a signal, not the tap. Today's rows are the app's own
`Pipeline` with its real Parakeet engine and a recording injector, from source at `92ef419`,
0.3 s apart (`bench/mac/today_mac.py`, which moves its data directory to a scratch one).
Today's app has one rung on macOS, the CPU (ADR 0003); `auto` and `cpu` gave the same times.

| | 2.8 s clip | 10.2 s | 21.9 s |
|---|---|---|---|
| Today: v2 int8, ONNX Runtime, CPU | 0.104 | 0.237 | 0.496 |
| **Prototype, `auto`: Metal** | **0.096** | **0.147** | **0.247** |
| **Prototype, `cpu`** | **0.129** | **0.386** | **0.829** |
| Prototype, `auto`, screen unlocked | 0.095 | 0.140 | 0.238 |
| Prototype, `cpu`, screen unlocked | 0.128 | 0.387 | 0.831 |
| Prototype, `auto`, with pipeline and history (`fab48d9`) | 0.090 | 0.150 | 0.248 |
| Prototype, `cpu`, with pipeline and history (`fab48d9`) | 0.136 | 0.400 | 0.852 |
| Engine alone, back to back, Metal (`bench/mac/engine.sh`) | 0.056 | 0.102 | 0.203 |
| Engine alone, back to back, CPU | 0.105 | 0.363 | 0.841 |

Each prototype row's seven runs lay within 10 ms, but for Metal on the longest clip, at
24 ms. Metal loses about 40 ms to a GPU that has been idle: the 2.8 s clip takes
0.056 s back to back, 0.078 s after a pause of half a second, and 0.095 s after 2 s or more,
flat out to 15 s. A dictation always follows a pause, so the rows in bold are the ones a
person gets. Inserting adds 170 to 176 ms for a paste, 150 of which is the settle delay, and
16 to 18 ms for typing 54 to 64 characters (`bench/mac/live.sh`).

#### 3. Launch to ready, and memory with the model loaded

From process start to the model having answered its warm-up (`bench/mac/launch.sh`).

| | Metal | CPU |
|---|---|---|
| The first load from a build directory | 5.5 s, of which the load was 4.7 s. Seen twice: see "Contradictions" | 5.7 s, the second time |
| A worker under a new file name, or a rebuilt one | 0.38 to 0.58 s (load 0.24 to 0.32 s) | not measured |
| Later runs | 0.23 to 0.24 s | 0.27 to 0.29 s |
| Later runs, screen unlocked | 0.24 to 0.25 s | 0.29 to 0.30 s |
| Later runs, with pipeline and history (`fab48d9`) | 0.28 s | 0.33 to 0.34 s |
| Later runs with the four warm-up lengths the other platforms use | 0.58 to 0.60 s | unchanged |
| Today's app: its engine's load alone, same harness | not applicable | 1.1 to 1.2 s |
| First dictation after an idle unload, 10.2 s clip, a hold of 0.4 s | 0.133 s | 0.391 s |
| First dictation after five idle minutes, model still loaded | 0.167 s | 0.382 s |

Today's app as a whole was not launched, so its launch to ready is not here.

MiB, worker only (`bench/mac/bar3.sh`). GPU memory is the rise in the graphics driver's
"In use system memory" (`ioreg`), system-wide; the system's wired pages rose by the same.

| | Footprint | Resident | GPU memory |
|---|---|---|---|
| Metal, just loaded | 134 | 196 | +453 |
| Metal, after 20 dictations of the 10.2 s clip | 91 | 171 | +453 |
| Metal, idle for 1 to 4 minutes | 91 | 171 | +453 |
| Metal, idle for 5 minutes | 91 | 171 | 0 |
| CPU, just loaded | 410 | 905 | none |
| CPU, after 20 dictations, and idle for 5 minutes | 429 | 925 | none |
| After the idle unload, either | 0 | 0 | 0 |

The resident process stays at 12.4 to 15.5 MiB of footprint through all of it. A loaded,
idle worker uses 0.2 to 0.3% of one core on either rung. ggml lets go of the GPU's memory by
itself between the fourth and fifth idle minute, which is the research note's figure.

#### 4. Cleanup

The Windows thread's method (`bench/mac/clean.sh`, the twin of `bench/win/clean.ps1`): 15
transcripts of three lengths as `CADENT_TEST_TEXT`, 1.8 s apart on Metal and 9 s on the CPU,
five of each length after one thrown away. Cleanup model: Qwen3 4B Instruct 2507 at Q4_K_M,
today's default, the copy already on this Mac. `llama-server` is the project's build b13842
for macOS arm64, as published. Today's figures are today's `Cleaner` on `llama-cpp-python`
0.3.38 built here with Metal, over the same transcripts (`bench/mac/today_cleanup.py`).

Seconds, median of 5:

| | Short | Medium | Long | Load |
|---|---|---|---|---|
| Today's `Cleaner`, Metal, cleanup alone | 0.298 | 0.672 | 1.339 | 0.72 |
| **Prototype, Metal, cleanup alone** | **0.244** | **0.550** | **1.088** | 0.88 to 0.99 |
| **Prototype, Metal, release to cleaned text** | **0.342** | **0.647** | **1.176** | |
| Today's `Cleaner`, CPU, cleanup alone | 0.716 | 1.518 | 3.579 | 3.97 |
| **Prototype, CPU, cleanup alone** | **0.540** | **1.276** | **2.435** | 4.19 |
| **Prototype, CPU, release to cleaned text** | **0.644** | **1.381** | **2.529** | |

The prototype's load is from the toggle to a generated token; the first load of the day
took 2.2 s. Today's whole path from release to cleaned text was not timed, as on Windows.

MiB of physical footprint, and the graphics driver's memory in use, system-wide:

| | Footprint | GPU memory |
|---|---|---|
| Both workers loaded on Metal: the tree | 804 | 3,830 |
| of which `llama-server` / speech worker / resident / leash | 666 / 124 / 12.1 / 1.6 | |
| After 16 dictations, Metal: the tree | 871 | 3,495 |
| Cleanup switched off, Metal | 95.5 | 481 |
| Paused, cleanup still on in `config.json` | 95.4 | 481 |
| Both workers loaded, cleanup on the CPU: the tree | 3,175 | 754 |
| After 16 dictations, cleanup on the CPU | 3,247 | 481 |
| Cleanup switched off, CPU | 88.9 | 480 |
| Today's `Cleaner` in its own Python process: loaded, after, unloaded (Metal) | 711, 740, 109 | not read |
| The same on the CPU | 3,106, 3,135, 103 | not read |

Of the 481 MiB that stays after cleanup is switched off, about 470 is the speech model.
Switching cleanup off ends `llama-server`, and that gives everything of its back.

#### 5. Behaviour against the ADRs and the darwin tests

Exercised on the live desktop (`bench/mac/live.sh`), into a window the script opened in a
scratch app bundle, after two minutes with the pointer still. The first nine steps were run
three times, the last with pipeline, history and cleanup in the build, with the same results:

- A hold of Ctrl+Cmd, seen by the real event tap as flags-changed events with their sides,
  started and stopped a dictation. The same with right Ctrl and right Cmd.
- The transcript was pasted into the window with Cmd+V, and the clipboard went back to the
  sentinel it held.
- A paste of `naïve café — ✓ 日本語 😀`, and the same typed, surrogate pair included, with a
  line long enough to need four events.
- The window named by its bundle identifier, `com.mikeallisonjs.cadent.livetarget`.
- A per-app override written in capitals matched that identifier and typed instead of
  pasting. One of `notify-only` inserted nothing and left the clipboard alone. One for
  another app changed nothing.
- `clipboard-no-restore` left the transcript on the clipboard, with the transient marker.
- Events carrying Cadent's tag were ignored by the tap, even when it was told to count
  posted keys. That is the rule that keeps Cadent's own Cmd+V out of the chord (the first
  two passes, by accident: the driver's keys still carried the tag).
- A tap of the cleanup chord (Ctrl+Shift+Option) switched cleanup on: `llama-server` loaded
  on Metal and nothing was typed.
- With cleanup on, "um so I think we should uh ship it on friday" arrived in the window as
  "So I think we should ship it on Friday.", 0.35 s after the release.
- When the pointer moved between two steps the script sent nothing for the rest.
- The clipboard was empty before the script and empty after it.

Seen on the screen (`cadent shown-check`, and screenshots of only those two places):

- The mark in the menu bar, in the menu bar's ink, in all three states by shape.
- The pill above the Dock, never key, ignoring the mouse, the app in front unchanged. Since
  redrawn to today's design, and each state's own drawing saved (`shown-check <dir>`): the
  microphone and a meter standing at the level it was given, the cleanup glyph, the sweep,
  "Cleaning up", "Paused", "Cancelled", and a failure cut to fit with an ellipsis.

The cleanup child's life (`bench/mac/behave2.sh`), listing what was left running after each:

- `SIGTERM` to the resident process, which is the arm of the loop the tray's Quit takes:
  nothing left, `llama-server` included.
- The resident process killed outright with the cleanup model loaded on Metal: nothing left.
- The same in the middle of a cleanup: nothing left.
- Cleanup switched off and on from the tray's stand-in: `llama-server` and its leash go and
  come back.
- `llama-server` killed: the next dictation is inserted raw, and the tray says cleanup is
  unavailable until it is toggled.
- No crash report named `cadent` or `llama-server` was written by any of it.
- With the leash holder itself killed first, the resident process starts another within a
  quarter of a second; killed a second later, it leaves nothing running. This was the one
  gap, closed in the fourth slice.

One at a time, and at login (`bench/mac/behave3.sh`):

- A second launch on the same data directory left at once, and the first logged the
  request to show its settings.
- After a quit, the next launch took the lock.
- Start at login, switched from the tray's stand-in, wrote
  `com.mikeallisonjs.cadent-rs.plist` under the scratch directory with this executable and
  `--data-dir`, which `plutil` accepts, and removed it again. Nothing named cadent was ever
  written to `~/Library/LaunchAgents`.

Exercised with no input sent (`bench/mac/behave.sh`, and the runs above):

- The loop from the stand-in hotkey to the injector's decision. All 144 timed dictations
  returned their text.
- Secure input found and its owner named, while the screen was locked:
  `secure keyboard input is on (loginwindow)`.
- The real pasteboard: text round trip, the transient marker present and absent, the change
  count moving, and the pasteboard left as it was found (the `--ignored` test).
- `SIGTERM` to the resident process: the worker closed its model and exited 0.
- The resident process killed outright, idle and in the middle of a run: the worker exited
  0 both times, within 2 s.
- `SIGTERM` to the worker with a Metal model loaded: exit 0. Killed outright: status 137.
  Either way the next dictation started a worker on the CPU and returned its text.
- No crash report named `cadent` was written.
- A variable set from Rust reached the engine: with `GGML_METAL_RESIDENCY_KEEP_ALIVE_S=7`
  set through `set_for_engine`, the engine logged `keep_alive = 7 s`.
- Idle unload and reload, and the grants read without asking.

In tests only:

- A typing failure never turned into a paste.
- A chord's events and their flags, as `test_chord_events_drain_modifier_flags_on_release`.
- Typing never cut inside a surrogate pair at the 20-unit edge.
- A posted modifier with no side on it.
- The key table against the chord grammar, and back.
- The mark as a template image holding all five rasters.

What this slice left out was built in the slices below, or is a row of
`docs/research/rust-parity.md` with its reason.

Could not be tested:

- **The microphone**, until the fourth slice: see below.
- **A key pressed by hand, and a click on the status item or its menu.** The tap saw keys
  posted by a test driver and was told to count them.
- **ADR 0002's open question**, whether a listen-only tap hears keys with Accessibility
  alone. T3 Code holds Input Monitoring as well, so this Mac cannot answer it.
- A real app: a terminal, a browser, a remote desktop client. The window was Cadent's own.
- A password field in front on an unlocked desktop, a worker that hangs, an Intel Mac, and a
  Mac with no Metal.

### Contradictions

- **"About 5 s once per app."** The first load took 4.7 s. A copy of the worker under a new
  file name in the same directory took 0.32 s, and a rebuilt worker in place 0.24 s. The
  first load from a second build directory, of a worker with different code, took 5.7 s
  again, on the CPU rung, because the backends start whichever rung is asked for. So the
  cost comes back with a new build in a new place, and what exactly macOS keys it on was
  not found.
- **Metal's lead over today's app is smaller in use than in the bench.** The research note
  has 2.2 times back to back and 1.6 times after a pause. Through the whole loop it is 1.1
  times at 2.8 s, 1.6 at 10 s and 2.0 at 22 s, because every dictation finds the GPU idle.
- **On the CPU the prototype is slower than today's app**, by 1.2 to 1.7 times, as the
  note found for Q4_K_M on this chip. On a Mac where Metal fails, the new app is a step back.
- **Today's key table has 5 and 6 the wrong way round.** `DARWIN_KEYCODES` gives `5` code 22
  and `6` code 23; the system's header has 23 and 22. A chord naming one binds the other in
  today's app. The table here follows the header. Today's table also has no `space`, so
  the Wayland default chord cannot be named on macOS; here it is code 49.
- **"No UI toolkit in the process"** holds, and costs more here than on the other two: an
  AppKit process is 13 MiB before it does anything, against 1.2 MiB private on Windows and
  6.9 MiB resident on Linux. The three figures are not the same measure.
- **"One executable costs about 10 MiB"** (Linux) and "under 1 MiB" (Windows): on macOS it
  costs nothing by footprint.
- **Reuse "as is"** held for `chord.rs`, `inject.rs`, the protocol, `inprocess.rs` and
  `wav.rs`. `audio.rs`'s capture compiled unchanged and was not exercised. It did not hold for `platform/mod.rs` (the paste chord
  was a constant, the refresh interval hung off the tier, and the loop assumed it could have
  the main thread), `speech/session.rs` (the warm-up lengths are Vulkan's), `speech/mod.rs`
  (the thread count read `/proc`), `speech/worker.rs` (no way to end it cleanly but its
  pipe) or `Cargo.toml` (the default feature cannot be built on macOS).
- **Writing zero does not take Cadent's tag off a keyboard event.** The test driver's keys
  kept the tag until they were made without it. Nothing in the app depends on clearing it.
- **A paste onto an empty clipboard leaves the transcript there.** There is nothing to
  restore, so nothing is put back. Today's `inject.py` does the same.
- **The first dictation waited on the microphone prompt**, and the loop with it, for the
  9 minutes macOS took to give up on the open. A release now gives up after 1.5 s instead.
- **A signal macOS ignores by default never reaches `sigwait`**, blocked or not, unless it
  has a handler; and one sent to the process lands on whichever thread has it unblocked,
  which on macOS was AppKit's. The stand-ins for the tray's items needed both put right.
- **`flock` and a process being started.** For the instant between fork and exec a child
  holds a copy of the lock, so a lock just let go can look held. Only the test met it.
- **The published `llama-server` needs nothing done to it** on macOS: Metal is in it, it
  lists the device, and it ran from where it was unpacked.
- **A worker ended politely is treated as a failed GPU.** After `SIGTERM` to the worker the
  next dictation runs on the CPU for the rest of the session. That is the shared code's rule
  for a worker that died, and on macOS it fires for one that did not.

### Fourth slice: the windows, the microphone, and a package

The Mac's screen was locked for the first half of this slice and unlocked for the second.
Nothing was typed or clicked in either.

#### The windows on a Mac

`cadent-settings` had compiled for macOS and passed its tests in CI, and no window had been
opened on one. All three open: from the tray's commands (by their stand-in signals), from a
second launch, and by hand.

What macOS owed, now wired:

- `settings/src/sys.rs`: the appearance (`AppleInterfaceStyle`), Increase Contrast with the
  system's own colours, Reduce Motion, the screen's shape, the memory size, and the open
  panel for a GGUF file. There is no system text size an app can read on macOS, as in
  today's adapter, so the scale stays 1.
- The three tray commands were already in the status item's menu, shown while
  `cadent-settings` is beside the executable.
- A tray host always exists on macOS: the menu bar. Pause and Quit stay in the menu.

What was wrong on a Mac and right on Windows:

- **The wizard's Accessibility page could never appear.** The wizard chose its pages when
  it opened, from a grant it assumed was there; the resident process says how the grant
  stands a moment later. Windows has no grant, so nothing showed it. The page now joins
  when the grant is found missing, and a reader already past its place is not moved.
- **"Everything runs on this PC"**, in the Speech pane, the wizard's welcome and the "may be
  slow" chip, is today's wording on every OS. On a Mac the window says "this Mac".
- **"Cadent types into every app, and adds one automatically if typing fails"**, under an
  empty override list, is Windows' story. macOS pastes and never learns a rule by itself
  (ADR 0001): "No app overrides. Cadent pastes into every app."
- **`CADENT_UI_NO_ACTIVATE` did not hold.** A window that is not active still came to the
  front with its app, as every app does when it starts. It took the foreground from T3 Code
  once, for six seconds, before the switch also started the app without activating it.

Right on a Mac as written, by `src/facts.rs`: Ctrl, Shift, Option and Cmd in the hotkey
captions; ADR 0012's banner, wizard body, "Open System Settings", waiting and granted
lines; "Start at login"; "Follows your Mac's Appearance setting"; `com.example.app` as the
identity's placeholder; no runtime drop-down; and the app picker fed by the resident
process's list of running apps.

Where a window differs from today's macOS app, and was left:

- Outside a bundle the window's process is `cadent-settings` in the menu bar, with a Dock
  icon. Inside the bundle below both processes are "Cadent Rust" and neither has a Dock
  icon, as today's app has none.
- While a window is in front the menu bar held the toolkit's app menu and nothing else.
  The fifth slice gave it a Mac's menus.
- The controls are the toolkit's own drawing on every OS, not AppKit's.
- The level meter had no role in the tree; since the fifth slice it is a progress
  indicator named "Microphone level". Every line of text says it can take the focus.

Measured (`bench/mac/pages.sh`, `windows.sh`; memory is the window's process alone):

| | |
|---|---|
| Settings window open | 58.2 to 59.3 MiB of footprint, 120 to 122 MiB resident, over 17 openings |
| History open | 49.8 to 50.4 MiB of footprint |
| Wizard open | 43.2 to 43.8 MiB of footprint |
| After close | The process is gone: nothing |
| Start to a window | 184 to 206 ms from starting the process, over 34 starts; 450 to 570 ms the first time after a build |
| From the tray's command to the window saying it is shown | 370 ms, once |
| Resident process, idle, before any window | 11.7 MiB of footprint |
| Resident process with the settings window open, and after it closed | 11.7 MiB, and 11.7 MiB |
| Size | `cadent-settings` is 13.7 MiB |
| Today's settings window on this Mac | not measured: it was not opened |

A window costs four times here what it costs on Windows (13 MiB private there). That is
not the same measure, and it is still the largest thing Cadent starts besides a model. It
leaves with the window.

Evidence, in `docs/research/settings-window/mac/`: 17 pages in dark and light, each written
by the window itself (`CADENT_UI_SNAPSHOT`), because a window under a lock screen cannot be
read from outside; the permission banner; and the accessibility tree of each page
(`ax/`), read through the AX API with no screen reader started.

- **Every control has a name**: 44 buttons, 49 tab buttons, 8 pop-up buttons, 6 check
  boxes, 5 lists, 3 text fields, 2 text areas, a slider and an incrementor.
- The sidebar is a tab group of seven tab buttons, the drop-downs are pop-up buttons with
  their chosen row as the value, the spin box is an incrementor with Increment and
  Decrement, and check boxes carry their state.
- The trees could only be read once the screen was unlocked. Under the lock screen the AX
  API answers for the app and for none of its windows, a plain AppKit window included.

What `windows.sh` showed, with no input: the tray's command opens the settings window
without a second resident process; the window unticks the overlay box as it opens and
`config.json` has it; starting Cadent a second time raises that window and starts no other;
History and the wizard open as processes of their own; quitting Cadent closes the window
still open; nothing is left running.

The wizard's permission and microphone steps, without a prompt: the permission page was
opened by telling the window the grant is missing (`ui.py --say`, `CADENT_UI_STEP=
permission`). Its button would ask the resident process to run `open` on the Accessibility
pane of System Settings; it was not pressed. The microphone page would open the device for
its meter; every window here ran with `CADENT_UI_NO_MIC`.

Not exercised: a key or a click in any window; the open panel, which is a system window;
Increase Contrast and Reduce Motion switched on (both read "off" here; the contrast look
is the Windows thread's sample colours, as on Windows); the app picker's list inside the
window; the wizard's download; today's macOS windows for their trees and their memory.

#### The leash and the microphone

- **The leash's gap is closed.** `bench/mac/behave2.sh` kills the holder, finds a new one,
  kills the resident process a second later, and finds nothing left running.
- **The microphone works.** The grant for T3 Code read "authorized" this time. One guarded
  run, inserting nowhere: 2.87 s of audio from a 3 s hold and 1.12 s from a 1.2 s hold,
  from the MacBook's own microphone through `cpal`, 93 and 65 ms from release to text. The
  room was not silent, so the scratch log and history of that run were deleted.
- The fix for the held loop is still shown against a stand-in device only: with the grant
  given there is no prompt to wait on.

#### A package, built and not installed

`packaging/macos/build_app.sh` lays out `Cadent Rust.app` from binaries that are already
built, and `scripts/build_dmg.py`, with three optional arguments added and its defaults as
they were, wraps it in today's drag-to-Applications disk image.

```sh
cargo build --release --workspace --no-default-features --features metal
packaging/macos/build_app.sh <target>/release <unpacked llama.cpp build> <out> 0.9.0
python ../scripts/build_dmg.py --version 0.9.0 --app "<out>/Cadent Rust.app" --stage <out>/stage --out-dir <out>
```

| | |
|---|---|
| Bundle identifier, name, data folder | `com.mikeallisonjs.cadent-rs`, "Cadent Rust", `~/Library/Application Support/Cadent Rust` |
| `Info.plist` | `LSUIElement`, today's `NSMicrophoneUsageDescription`, `CadentDataFolder`, and `LSMinimumSystemVersion` 13.3, the highest among its binaries (`llama-server`'s; Cadent's own are 11.0, today's app is 15.0) |
| Signature | Ad hoc. No identity was looked for and nothing was notarised |
| **Disk image** | **30.5 MB**, against v0.8.0's 119 MB |
| Bundle | 64.6 MiB |
| of which `llama-server` and its ten libraries | 33.5 MiB |
| `cadent-speech` | 14.3 MiB |
| `cadent-settings` | 13.7 MiB |
| `cadent` | 3.0 MiB |
| Icon and licences | 0.2 MiB |
| Models | None ship. The wizard downloads the speech model at first run (Parakeet v2, 475 MB, or the 110M model, 135 MB, on a slow processor); the cleanup model (2.5 GB) is downloaded when cleanup is first switched on |

The data folder is the one thing that needed code: a bundle names it with
`CadentDataFolder` in its `Info.plist`, and `config::data_dir` reads that. The lock file and
the LaunchAgent's label were the prototype's own already.

Smoke test, from the scratch directory, on a scratch data directory, with `open`, so that
the bundle and not T3 Code answered for it: macOS lists both processes as "Cadent Rust",
`com.mikeallisonjs.cadent-rs`, type UIElement, so no Dock icon; with no Accessibility grant
the resident process logged that it is waiting for one, made no event tap and raised no
prompt; the speech worker loaded on Metal; the settings window opened and closed; nothing
was left running. `llama-server --list-devices` from inside the bundle lists Metal.

What Mike would have to allow, and was not asked for: Accessibility for "Cadent Rust"
(System Settings, Privacy & Security, Accessibility), and the microphone at the first
dictation. An ad-hoc signature is its own identity each time it is made, so a rebuilt
bundle loses both grants.

Not done: the bundle was not copied to `/Applications`, not registered for login, not
mounted and installed, and not opened from the disk image. The licence texts of `slint` and
of the Rust crates are not in it yet; that is the Windows thread's notices work.

#### Live on the unlocked desktop, once Mike said the Mac was free

The screen was unlocked and the Microphone grant for T3 Code read "authorized", both
checked before anything ran. Every send went into a window the scripts opened, after two
minutes with the pointer still; once the pointer had moved eight seconds earlier and the
script sent nothing until it had been still again.

Ran live, on the build at `527a700`:

- **`bench/mac/live.sh`, all eleven steps**: the hold through the real tap with either
  hand's keys, the paste, Unicode pasted and typed, the three overrides, no-restore, the
  empty clipboard, a tap of the cleanup chord, and a cleaned paste. The clipboard was left
  as it was found, another app's marker beside the text included.
- **A real dictation, end to end** (`bench/mac/live-mic.sh`). The bench clip was played
  through the Mac's own speakers at a third of the volume, the MacBook's microphone heard
  it, the chord was held for 4.2 s through the tap, and the window received "Can you pick
  up milk and eggs on the way home tonight?", word for word: 4.01 s of audio, 93 ms from
  release to text, 175 ms to paste. The volume setting was not changed.
- **The pill's meter on the real level**, captured from the screen in the middle of that
  hold: the microphone glyph and bars standing at what the microphone heard
  (`screen-pill-recording-real-microphone.png`).
- **The three windows as a person gets them** (`bench/mac/live-windows.sh`): each came to
  the front when its tray command was raised, was captured from the screen with its title
  bar (`screen-settings.png`, `screen-history.png`, `screen-wizard.png`), and when it
  closed the app that had been in front was in front again. The settings window's meter
  was listening to the real microphone, in a quiet room.
- **Cmd+Q closes a window. Cmd+W does not.** Both were sent to the test's own windows.
  A Mac user expects Cmd+W to close; the toolkit gives the window no such shortcut.

Did not run, and why:

- **The fix for the loop held by the microphone prompt, against the real prompt.** With
  the grant given there is no prompt left to wait on. It stands on its test with a slow
  stand-in device.
- **Anything that needs a hand.** No key was pressed by a person and nothing was clicked.

What only a person can do is in one list now: "By hand, on the Mac", at the end of this
section.

### Fifth slice: what stood between the draft and a beta

The Mac's screen was locked for this slice so far. What needs a window in front is written,
tested as far as a test reaches, and marked where it has not been seen working.

#### Built

- **A Mac's menu bar for Cadent's windows** (`settings/src/mac_menu.rs`). The toolkit's own
  menu had the application's items and nothing else. Now: the application menu (About
  Cadent in the settings window, Hide, Hide Others, Show All, Quit), **Edit** (Undo, Redo,
  Cut, Copy, Paste, Select All) and **Window** (Close with Cmd+W, Minimise with Cmd+M,
  Zoom). Close and Minimise go to the window the ordinary way. The toolkit draws its own
  text boxes, so AppKit has nobody to send Copy to: each Edit item hands its command to the
  window as the keys of its shortcut, pressing Command for it only when nobody is holding
  Command already.
- **"About Cadent…" in the status item's menu**, under "History…" as on Windows. It opens
  the settings window on its About page, which carries Slint's attribution. Raised the way
  the menu item raises it, the window opened with `--pane about` and the page was captured.
  This keeps the royalty-free licence possible on macOS as well; it chooses nothing.
- **The level meter has a role**: a progress indicator named "Microphone level", whose
  value is the newest bar out of a hundred. That is the shared markup.
- **The About page finds its licences inside a bundle** (`Contents/Resources/licenses`) as
  well as beside the program.
- **`bench/mac/live_keys.py`**: gives the text box on the App overrides page the keyboard
  through the accessibility API, sends letters, Cmd+A, Cmd+C, Cmd+V, Cmd+Z, Cmd+X and Cmd+W
  into that window only, reads the menus and the box back, and puts the clipboard back.

#### A click on a notification

Built in the sixth slice: `platform/darwin/notices.rs`.

#### Third-party notices

The shared script landed while this slice was being written, and the bundle build calls
it: `packaging/notices.py` for `aarch64-apple-darwin` with the Metal feature and the
`llama-server` release. It found 20 crates that only a Mac links and that publish no licence
file in their source: the `objc2` family, `block2`, `dispatch`, `dispatch2` and
`accesskit_macos`. Their texts are in `packaging/licenses/supplied/` with where each came
from. `dispatch` states MIT and its project publishes no licence file and no copyright
line; its text is in the sixth slice.

The bundle's `Contents/Resources/licenses` now holds a text for every one of the 234 crates
linked, Cadent's own, and llama.cpp's three, 3.3 MiB in all, and the About page's link opens
it. The bundle is 68.1 MiB and the disk image 31.6 MB.

#### The package job in CI

The `package` job landed too, and has a macOS row: it fetches llama.cpp's release asset by
its pinned tag and checks its SHA-256, builds the workspace with Metal, runs
`packaging/macos/build_app.sh` and `scripts/build_dmg.py --app`, verifies the ad-hoc
signature, and uploads the disk image as an artifact of the run. No release, no tag, no
identity, no secret. No release, signing, notarisation, Store or tag workflow was touched.

### Sixth slice: the macOS column, finished

Every macOS cell of `docs/research/rust-parity.md` that was partial or missing was gone
through in order.

| macOS column | present | partial | missing | not planned | by hand | n/a |
|---|---|---|---|---|---|---|
| Before this slice | 96 | 13 | 7 | 19 | 0 | 5 |
| After | 107 | 0 | 0 | 21 | 7 | 5 |

No cell is partial or missing. Seven are **by hand**, and the list at the end of this slice
is those seven. The slice was written with the screen locked; three cells and the fifth
slice's two live checks waited on that, and were run when Mike unlocked it: see "Live, once
the screen was unlocked" below.

#### Built

- **Notices in Notification Center** (`platform/darwin/notices.rs`), where today's app puts
  them. From the bundle each notice is handed to `UNUserNotificationCenter`, a new one
  taking the last one's place, and a click is handed to the resident process, which opens
  the pane the notice leads to. macOS gives Notification Center to a bundle only, so a
  bare executable keeps its notices in the log, and that is why no test or bench run can
  raise the question macOS asks the first time. `CADENT_TEST_QUIET_NOTICES` keeps a bundle
  quiet the same way for a smoke launch.
- **The pill is the shared pill, and it fades.** `platform/darwin/pill.rs`, the Mac's own
  copy of the pill's arithmetic, is deleted. `pilldraw` paints the capsule, glyph, meter
  and label as it does on Windows and X11; AppKit draws the label's letters into a grey
  bitmap and shows the finished pixels, tagged sRGB, at the display's scale.
  `pill::Motion` moves it: 100 ms in, 180 ms out, 150 ms to a new width, recording at once,
  and everything at once when Reduce Motion is on.
- **About Cadent from every window.** The application menu's "About Cadent" turns the
  settings window to its About page; in the wizard and the history window it asks the
  resident process to open the settings window there. With "About Cadent…" in the status
  item's menu, the page that carries Slint's attribution is one choice away from anywhere
  Cadent has a menu. The bundle ships Slint's three licence texts:
  `LicenseRef-Slint-Royalty-free-2.0.md`, `LicenseRef-Slint-Software-3.0.md` and
  `GPL-3.0-only.txt`, under `Contents/Resources/licenses/crates/slint-1.19.1/LICENSES/`.
- **A bundle is not made without its licence texts.** `build_app.sh` piped the notices
  script through `tail`, which hid its failure: run without `cargo` on the `PATH` it laid
  out and signed a bundle holding three licence files in place of 238 crates' texts. It
  now stops, says so, and leaves no bundle. Found when a rebuild here did exactly that.
- **One version.** `build_app.sh` takes the bundle's version from `rust/Cargo.toml` unless
  one is given, and the CI row names the disk image after the bundle's.
- **`dispatch`'s licence text is the standard one.** The `dispatch` project
  (`github.com/SSheldon/rust-dispatch`) publishes no licence file and no copyright line;
  its `Cargo.toml` says `license = "MIT"` and `authors = ["Steven Sheldon"]`. The text
  shipped is SPDX's `MIT.txt` unchanged, with its placeholder line replaced by "Copyright
  (c) Steven Sheldon". No year is given because the project states none. `SOURCES.md` says
  where each part came from.

#### Run on the Mac, and what each run read

All on scratch data directories, notify-only, with a clip as the microphone unless said.

| Run | What it showed |
|---|---|
| `bench/mac/mic-chosen.sh`, the real microphone | "MacBook Pro Microphone" opened by its name at 48,000 Hz: 1.39 s of audio from a 1.5 s hold. A name no device has: a warning, the default opened, 1.39 s again. This Mac has one input device. What the room said was not kept |
| `bench/mac/download.sh speech` | The app's own downloader, from Hugging Face. Cancelled by the tray's stand-in at 43,469,882 bytes: the child gone, the part file kept. Started again: carried on from that byte, 475,491,840 bytes with the pinned SHA-256, loaded on Metal, a dictation in 101 ms, 8 s after the restart |
| `bench/mac/download.sh cleanup` | The 808 MB cleanup row the same way: cancelled at 41,172,434 bytes, carried on, SHA-256 matched, `llama-server` ready on Metal in 894 ms, a cleaned dictation in 197 ms from release |
| `bench/mac/download.sh unknown` | A cleanup file no row names: "isn't a model Cadent can download", the path it looked at, and dictation carried on raw |
| `bench/mac/v3.sh` | Parakeet v3 fetched (485,425,504 bytes), ready on Metal in 170 ms. An English clip of 2.76 s seven times: 97 to 102 ms from release to text, median 101, the same words as v2. A German sentence of 5.33 s in 103 ms and a French one of 4.35 s in 87 ms, every word right; the German full stop came out as a comma. The two sentences were spoken into files by the system's voices (`say -o`), not through the speakers |
| `cadent pill-fade` | The panel's opacity and width read every 10 ms. Coming up: full after 134 ms through 6 different opacities. A wider label: 137 to 252 points in 167 ms. Going: gone after 196 ms and 191 ms through 10 opacities. Recording: full at the first reading. With `CADENT_TEST_REDUCE_MOTION`: every change complete at the first reading |
| `cadent shown-check <dir>` | The eight pill states drawn by the shared painter and saved by the view itself; looked at |
| `bench/mac/dmg.sh` | The disk image attached read-only at a scratch mount point, hidden from the Finder: the app and the Applications link, the ad-hoc signature verified, version 0.9.0. The app run from inside the image: speech ready in 8.0 s (a first load from a new place) and cleanup in 11.0 s, one cleaned dictation, 400 ms from release. Run again from the final image at the same mount point: 0.17 s, 0.6 s and 168 ms. Nothing left running, the image detached, nothing copied to `/Applications`, no data folder made |
| `bench/mac/elsewhere.sh` | The Vocabulary page open; another program wrote a term to `vocabulary.json`; the window's own picture two seconds later shows it and "2 terms" |
| `bench/mac/bar1.sh` | Idle, worker unloaded: 13.3 MiB of physical footprint before a dictation and 13.9 after, 14 readings each at 10 s (`proc_pid_rusage`). It was 13.0 before notices and the shared painter were linked |

The bundle is 68.2 MiB (`du`), its licences 3.3 MiB for 238 crates, and the disk image
31,451,384 bytes (`ls`).

#### Live, once the screen was unlocked

Confirmed unlocked first, with T3 Code in front. The trees and the announcements send no
key; the two key checks waited until the pointer had been still for two minutes, sent keys
only while Cadent's own window was in front, and saved and restored the clipboard, which
was empty before and after.

- **Cadent's menus were not on screen, and now are.** The first run of `live_keys.py` read
  the menu bar and found the toolkit's default: its application menu and nothing else. The
  toolkit puts its own menu bar back whenever a window becomes active, over the one
  `mac_menu` installs, and only its backend's builder can switch that off. The settings
  program now builds the backend itself on macOS (`choose_backend`), with a direct
  dependency on `i-slint-backend-winit` pinned to the toolkit's version. No key had been
  sent when this was found. Read again: the application menu (About Cadent, Hide, Hide
  Others, Show All, Quit), Edit (Undo, Redo, Cut, Copy, Paste, Select All) and Window
  (Close, Minimise, Zoom, and what macOS adds).
- **`live_keys.py`**, into the text box on App overrides: c, a, b typed and the box held
  "cab"; Cmd+A, Cmd+C put "cab" on the clipboard; Cmd+V over the selection left "cab" and
  again made "cabcab"; Cmd+Z emptied the box; Cmd+W closed the window.
- **`live-record.sh`**: the settings window came to the front with its recorder waiting;
  Ctrl+Option, posted for 700 ms and heard by the resident process's real tap, became the
  hotkey in `config.json`; the log says "now <ctrl>+<alt>"; held again for 3.2 s it started
  a dictation, 102 ms from release to text, in the same process.
- **`alerts.py`**, listening for `AXAnnouncementRequested` with VoiceOver off and pressing
  buttons through their accessibility action: "Step 2 of 5 — Microphone & basics" after
  Next, "Step 1 of 5 — Welcome to Cadent" after Back, "Removed “Kubernetes”." after Remove.
- **The trees** of all 17 pages were read again (`pages.sh`) and saved over the old ones
  in `docs/research/settings-window/mac/ax/`: the meter is "ProgressIndicator
  title="Microphone level"" on the General page and the wizard's microphone page, and each
  window has gained the one text element the announcements go through.

#### The focus ring, after the Linux thread's change to it

`Ring` in `settings/ui/controls.slint` now takes the size of the control it rings. On a Mac
the ring had been the same dot in the middle of the control that Linux saw; with the change
it goes round the control. `bench/mac/ring.sh` captures it with the screen locked: each
window moves its own focus on inside its own process (`CADENT_UI_TAB`) and writes down its
own pixels, so no key is sent. Captured in dark and light from a build with the old markup
and from the current one, and compared pixel by pixel:

- A button, a checkbox, a combo box, a text field and the overrides list: a dot before, a
  ring round the control now, 2 px wide and 3 px outside it, the same in both looks.
- The tabs: no difference between the two builds. The sidebar is one Tab stop and its ring
  goes round the whole sidebar; it does not use `Ring`.

The pictures are in `docs/research/settings-window/mac/focus/`, with two from before.

#### Shared code this slice changed

- `settings/Cargo.toml`, `settings/src/main.rs`: on macOS the toolkit's backend is built
  with its default menu bar off.
- `settings/src/main.rs`: `CADENT_UI_TAB`, a test switch that moves a window's focus inside
  its own process.
- `src/lib.rs`: `paint` and `pilldraw` build on macOS as well.
- `src/tray.rs`: on macOS `notify` also hands the notice to Notification Center.
- `src/platform/mod.rs`: `on_asked` gives macOS its hearer, for a click on a notice.
- `src/resident.rs`: `SIGXFSZ` stands in for the tray's "Cancel download" under
  `CADENT_TEST_SIGNALS`, on every Unix.
- `src/audio.rs`: one log line naming the device a recording opened and its rate.
- `settings/src/main.rs`: About from the application menu in every window;
  `CADENT_UI_SNAPSHOT_AFTER_MS` chooses when a window writes its own picture.
- `Cargo.toml`, `Cargo.lock`: `block2`, `objc2-user-notifications`, four more AppKit and
  Foundation features, for macOS only.
- `packaging/licenses/supplied/`: `dispatch` redone, `objc2-user-notifications` added.
- `.github/workflows/rust.yml`: the macOS row of `package` takes the version from the bundle.

#### The two decisions of 2027-01-01, on a Mac

The shared code for both is the Windows thread's (`src/bring_over.rs`, `src/cleanup.rs`);
this is what was checked and changed for macOS. Mike's own Cadent folder is on this Mac and
was never named, read or looked for: every run set `CADENT_DATA_DIR` to scratch, where the
app looks for nothing of today's, and the folder brought from was a made-up one in scratch,
written by today's storage code with today's data directory pointed at scratch first.

- **Where today's folder is.** `~/Library/Application Support/Cadent`: today's `config.py`
  asks `platformdirs` for `user_data_dir("Cadent", appauthor=False)`, and
  `bring_over::todays_folder(System::Mac)` names the same, with its test. The bundle's own
  folder is `Cadent Rust`, now pinned by a test that reads the `Info.plist` that ships.
- **End to end in scratch** (`bench/mac/arrive.sh`): 29 settings, 2 terms, 1 snippet and 3
  dictations came across, with both app overrides and the cleanup model's path moved into
  the new folder; the app started with no wizard, loaded speech and cleanup on Metal and
  dictated. `autostart` and `paused` did not come, and no agent was written, in scratch or
  in `~/Library/LaunchAgents`. A second start brought nothing and kept a hotkey changed by
  hand in between. A start with no folder to bring from opened the wizard. The made-up
  folder hashed the same before and after.
- **A chord with 5 or 6 in it.** Today's Mac keycode table has those two keys the wrong way
  round (Carbon's 5 is 23 and 6 is 22), and today's recorder writes a chord through the same
  table, so a person who pressed 5 has "6" in `config.json`. This app numbers the keys as
  Carbon does, so a chord brought across on a Mac has the two change places, and the record
  says so. Every other token today's Mac app can store (the four modifiers, either side of
  each, the letters, the digits, F1 to F20) parses here and names the same key, with a test.
  Today's table itself was left alone.
- **Engines, devices and runtimes.** Today's Mac code stores `faster-whisper` or `parakeet`
  as the engine, the ten model names every system has, and `auto` or `cpu` as both
  runtimes; there is no MLX, Core ML or Metal name to map. The shared mapping covers all of
  them, and a Whisper model became Parakeet v2 in the run.
- **No Accessibility, and no wizard to say so.** Somebody whose settings came across starts
  with setup finished, and a new program has no grant. Before, the tray's mark and its menu
  item were all that said so. Now such a start also opens the settings window, whose banner
  has the button that leads to the grant, and raises a notice. Run with the grant stood in
  as missing (`CADENT_TEST_NO_ACCESSIBILITY`): the log has the warning, the notice and the
  settings window opening. No grant was asked for.
- **No microphone.** macOS gives an app it has not allowed a recording of zeros and no
  error, and the app took that for silence and said nothing. Today's app says "Nothing was
  heard… check Microphone permission", on a Mac only; the words were in this app and
  nothing used them. Now a recording that is all zeros fails on the pill and raises that
  notice, naming Cadent where today's names the terminal. Run with a clip of zeros.
- **The notice.** The title is 36 characters and the body is kept under 250. On macOS each
  notice now stays in Notification Center beside the others; before, each took the last
  one's place, and the one that says what came across would have been replaced at once by
  the download's. Where notifications are off, the About page says what came across, in
  full, with a link to `brought-over.json`; it is also in the log.
- **"Cleanup must keep at least".** It shows on Speech & cleanup at 70 %. On Metal with the
  808 MB model (`bench/mac/guard.sh`): the sentence of `jfk.wav` came out whole, at both
  settings, four runs of four; "Send the contract to Dana, not to the whole team, and ask
  her to sign it, not just read it." was shortened to keep 0.55 and set aside at the 0.70
  floor, and after the settings window set 40 % the next dictation in the same process
  took the shorter text. The clip is not on this Mac, so its sentence stood in for the
  transcript. The control's name in the accessibility tree was not read: the screen was
  locked, and `pages.sh` reads it when it is not.
- **Every script that starts the app sets a data folder.** `start.sh`, `ui.py` and the
  scripts that launch by themselves already did. `behave.sh` and `engine.sh` call the
  engine and a test driver directly, which read no data folder; they now set one as well.

- **The microphone's name.** Today's app stores the `name` that `sounddevice` (PortAudio)
  gives a device, as it stands, with nothing added or cut. On macOS that is Core Audio's
  name for the device, and this app lists the same one: the audio library reads
  `kAudioDevicePropertyDeviceNameCFString`. On this Mac today's listing code, run in the
  scratch environment with no stream opened, and `cadent input-devices` both print
  "MacBook Pro Microphone". So a stored name matches as it is, and the Linux renaming has
  no macOS counterpart to rename. What was added at the same seam
  (`platform/darwin/microphone.rs`, with tests over made-up names): a name that differs
  only in its case or in blanks at its ends is brought as this app lists it, and one that
  is not listed is not connected, which is kept for when it is, with the notice saying the
  default records until then. Linux sets the default there; on a Mac the usual cause is a
  headset left elsewhere, and today's app keeps the choice too.
- **A saved microphone that is not there at a dictation.** The app already fell back to
  the default and said so in the log only, as today's does silently. Now a notice says so,
  once for as long as it lasts, and leads to the General page. Run on this Mac with the
  real microphone (`bench/mac/mic-arrive.sh`): brought across as "MacBook Pro Microphone",
  two dictations recorded from it; brought across as a made-up headset, the value was
  kept, both dictations recorded from the default, and the notice came once.

- **A microphone that will not open.** The Windows thread's shared notice, run on a Mac
  with its stand-in (`bench/mac/mic-refused.sh`): each of two dictations raised "The
  microphone could not be opened (the device is in use by another program). Nothing was
  recorded." once, with no advice about Windows and without the all-zeros notice, which
  the code reaches only when the microphone did open; a new start without the stand-in
  dictated as usual. Nothing needed changing for macOS.

Shared code changed: `src/bring_over.rs` (the 5 and 6 of a Mac chord), `src/keys.rs` and
`src/config.rs` (tests), `src/resident.rs` (the zeros, and the settings window at a start
without the permission, macOS only), `src/facts.rs` (the microphone words, for Cadent by
name), `src/audio.rs` (which chosen microphone the last recording did without), `settings/src/panes/about.rs` and `settings/src/settings.rs` (what came across, on
the About page of every system).

#### By hand, on the Mac

What only Mike can do. Nothing here was done for him, and nothing asks macOS for a grant
until he does. The bundle must be started with a scratch data directory, or it uses
`~/Library/Application Support/Cadent Rust`:

```sh
open --env CADENT_DATA_DIR=$HOME/bench-agentx/data-try "$HOME/bench-agentx/package/Cadent Rust.app"
```

1. **The status item.** Click the mark in the menu bar. The menu reads: a status line,
   "Clean up transcripts (AI)", "Pause dictation", "Open System Settings", "Settings…",
   "History…", "About Cadent…", "Start at login", "Quit".
2. **Accessibility.** Choose "Open System Settings" and switch "Cadent Rust" on. Within
   two seconds the mark changes to its ready shape.
3. **The microphone.** Click into a text editor, hold Ctrl+Cmd and speak. macOS asks
   whether "Cadent Rust" may use the microphone; before it is answered the menu still opens
   and Quit still quits. Allow, and dictate again: the pill fades in above the Dock, its
   bars follow the voice, and the sentence is pasted.
4. **Notifications.** Quit, and start again with `data-auto` in place of `data-try`; that
   folder inserts nowhere. Dictate: macOS asks whether "Cadent Rust" may send
   notifications. Allow, and dictate again: "Cadent — nothing inserted" appears as a
   notification.
5. **Start at login.** Choose it in the menu, log out and in: the mark is back. Choose it
   again to remove the agent.
6. **Increase Contrast** (System Settings, Accessibility, Display), then "Settings…": the
   window draws in the system's own colours and the Theme row says why.
7. **Reduce Motion**, in the same place: the pill appears and goes at once.
8. **VoiceOver** (Cmd+F5) on the settings window: each control is read with its name, the
   meter as "Microphone level", and "Removed …" is spoken when a vocabulary term is removed.
9. **Signing, notarisation, a release, the merge.** Rebuilding the bundle makes a new
   ad-hoc signature, and macOS asks for steps 2 to 4 again; a Developer ID ends that.
10. **The first start with Mike's own settings.** Started with no `CADENT_DATA_DIR`, the
    bundle uses `~/Library/Application Support/Cadent Rust` and, that being empty, brings
    settings, words and history from Cadent's folder, which it only reads. No wizard; the
    settings window opens with the Accessibility banner; About says what came across.
11. **That notice on screen**, once notifications are allowed: "Cadent — your settings came
    with you", still in Notification Center after the ones that follow it.
12. **The name VoiceOver is given for "Cleanup must keep at least".** The screen was locked
    each time this could have been read from the accessibility tree; with it unlocked,
    `bench/mac/pages.sh` reads it, or VoiceOver says it on Speech & cleanup.

## Linux, second slice

The Linux layer brought level with what the resident process now does, and run on a desktop.
The Linux sections at the top of this file are the first prototype and stand as measured
then; this section says what changed since. Everything here ran on seven (i7-6700HQ, 4 cores,
GTX 1060 6 GB, Plasma 6.8.2 on Wayland).

### What is here

| Part | How | File |
|---|---|---|
| Cleanup child's leash | A helper process (`cadent leash <pid>`) holds a pipe to the resident process and a pidfd on `llama-server`. When the pipe closes, however the resident process ended, it kills the server | `src/platform/linux.rs` |
| Single instance | `flock` on `cadent-rs.lock` in the data directory | `src/platform/linux.rs` |
| Run at login | An XDG autostart entry, `com.mikeallisonjs.cadent.rs-prototype.desktop`, with `TryExec=` and, for a copy started on a data directory of its own, `--data-dir` | `src/platform/linux.rs` |
| Notifications | `org.freedesktop.Notifications`, which is where today's tray messages go on Linux (ADR 0014) | `src/platform/linux.rs` |
| Tray menu | Today's: the status line, ticks for cleanup, pause and start at login, "Ask my desktop" on the Wayland tiers, Quit | `src/tray/sni.rs` |
| Pill, X11 | Today's capsule: glyph, 14-bar level meter, label. Painted with the Windows pill's painter; the label is drawn by the X server and read back as a mask | `src/platform/x11_pill.rs` |
| Cleanup chord, Wayland | Bound through the portal beside the dictation chord. `<ctrl>+<cmd>+c` stands in where the configured chord names no key (ADR 0008) | `src/platform/portal_input.rs` |
| Focused app, KDE Wayland | KWin's `org_kde_plasma_window_management`, so per-app overrides match by app id (ADR 0009) | `src/platform/plasma_windows.rs` |
| Restore token | Saved with what it was granted for, and not offered to a session that asks for something else | `src/platform/portal_input.rs` |
| A shortcut with no key | Noticed from the desktop's list, said once, and repaired by "Ask my desktop" through `ConfigureShortcuts` | `src/platform/portal_input.rs` |
| A worker ended from outside | Told apart from a crashed one by its exit status; only a crash or a hang takes the GPU off the ladder | `src/speech/session.rs` |

The names are a prototype's own. Today's app locks `cadent.lock` and writes
`com.mikeallisonjs.cadent.desktop`, so the two neither shut each other out nor overwrite each
other's login entry. There is still no pill on the Wayland tiers, as ADR 0014 has it.

### Shared code this slice changed

- `platform/mod.rs`: `HotkeyTap::watch_also` (a default that does nothing) and
  `runnable_cleanup_combo` are new. `autostart()`, `single_instance()`, `adopt_child()` and
  `physical_cores()` gained Linux branches.
- `resident.rs`: two lines. It calls `watch_also` before the tap starts, and the cleanup
  chord goes through `runnable_cleanup_combo`. Before, a cleanup chord with no key fell back
  to the dictation chord's default on Wayland.
- `speech/session.rs`: `died_of_a_fault` decides whether a dead worker counts against the
  GPU. On Unix a worker ended by `SIGTERM`, `SIGKILL`, `SIGINT` or `SIGHUP`, or one that
  left with status 0, does not. Windows is unchanged: every death counts.
- `tray.rs`: `Tray::notify` sends a desktop notification on Linux. The unused
  `View::pause_label` is gone.
- `tray/sni.rs`: the menu was rebuilt from the view, with ticks.
- `main.rs`: `cadent signal <pid> down|up|quit|pause|cleanup|autostart` and `cadent leash
  <pid>` on Linux.
- `Cargo.toml`: `wayland-protocols-plasma` on Linux.
- `platform/win32/paint.rs` is compiled into the X11 pill by path and is not changed. The
  layout and drawing in `x11_pill.rs` repeat `win32/overlay.rs`; both belong in one shared
  module once the branch is quiet.

### The three bars again

**1. Idle under 20 MiB with the workers unloaded: passed.** The real, locked KDE Wayland
session, sampled every 10 s for 130 s (`bench/real.sh`, `bench/bar1.sh`).

| | First prototype | Now |
|---|---|---|
| Before any dictation, RSS / PSS / anonymous | 6.9 / 4.3 / 0.9 MiB | 9.1 / 6.4 / 1.0 MiB |
| After a dictation from the real microphone | 9.7 / 5.7 / 2.0 MiB | 11.8 / 7.8 / 2.2 MiB |
| CPU | 0.000 to 0.015% of one core | 0.008% |

The 2 MiB is the larger executable (3.8 to 6.0 MiB on disk), mapped and clean.

**2. Hotkey release to text: passed on Vulkan, failed on the CPU from 11 s, as before.**
Seconds, median of 7 after one is dropped, through the real XRecord hotkey (`bench/bar2.sh`).

| | 3.5 s clip | 11.0 s | 22.0 s |
|---|---|---|---|
| Today: Parakeet v2 on ONNX Runtime, landed on the CPU | 0.460 | 0.825 | 1.590 |
| First prototype, Vulkan | 0.123 | 0.326 | 0.541 |
| **Now, Vulkan** | **0.134** | **0.359** | **0.577** |
| First prototype, CPU | 0.374 | 1.068 | 2.192 |
| Now, CPU | 0.387 | 1.118 | 2.240 |

It is 11 to 50 ms slower than the first prototype. With `history_enabled` off the 22 s clip
takes 0.548 s again, so the difference is the history row written before the text is
inserted. Today's figures are the ones measured for the first prototype.

**3. The portal path as ADRs 0007 and 0008 have it: passed again** on KDE Wayland (a
headless KWin with KDE's portal backend on a private bus) and on X11 (a private rootful
Xwayland): first grant with both shortcuts bound, a real hold of the hotkey, paste and
restore, restart on the restore token with no dialog, and XTEST typing.

**Launch.** Speech is ready 1.3 s after the process starts on Vulkan with a warm shader
cache, 0.5 s on the CPU, and 8.6 s the first time a worker of that name runs. The tray and
the hotkey are up within 0.1 s. Today's app spends 0.55 s importing and 5.4 s loading
Parakeet.

### Cleanup

Qwen3 4B Instruct 2507 at Q4_K_M, fetched by the app's own downloader. The worker is
llama.cpp's `llama-server` b13842, the Vulkan build for Ubuntu, unpacked beside the
executable. Today's figures are today's `Cleaner` on `llama-cpp-python` 0.3.38 in a bare
Python process (`bench/today_cleanup.py`), two seconds between transcripts. The prototype's
are 16 event-driven dictations (`bench/clean.sh`), the first dropped.

| Seconds, median of 5 | about 11 words | about 30 | about 60 |
|---|---|---|---|
| Today, GPU, cleanup alone | 0.496 | 0.892 | 2.074 |
| **Prototype, GPU, cleanup alone** | **0.483** | **0.872** | **2.035** |
| **Prototype, GPU, release to cleaned text** | **0.650** | **1.032** | **2.202** |
| Today, CPU, cleanup alone | 3.103 | 4.892 | 8.401 |
| **Prototype, CPU, cleanup alone** | **2.016** | **4.594** | **8.512** |
| **Prototype, CPU, release to cleaned text** | **2.395** | **5.006** | **8.915** |

- On the GPU all 15 cleaned texts are word for word today's. On the CPU 8 of 15 are.
- The first cleanup after a load takes 2.3 s on the GPU where a warm one takes 0.5 s.
- The CPU runs use four threads, one per physical core.

| | Today | Prototype |
|---|---|---|
| Load, GPU | 7.8 s (one run) | 3.0 s; 10.2 s the first time this server ran |
| Load, CPU | 3.3 s | 7.8 to 8.1 s |
| Cleanup model loaded on the GPU | 840 MiB private | 840 MiB RSS, of which 148 anonymous; 3,022 MiB of GPU memory |
| The same after 16 cleanups | 881 MiB private | 992 MiB RSS, 285 anonymous; 3,023 MiB on the GPU |
| Cleanup model loaded on the CPU | 3,195 MiB private | 4,776 MiB RSS: 2,353 anonymous and 2,385 mapped file |
| After cleanup is switched off | 545 MiB still held on the GPU run, 243 on the CPU run | 0: the process is gone |

- **Both workers loaded on the GPU at once:** the tree holds 1,026 MiB RSS (235 anonymous)
  and 3,492 MiB of the card's 6 GiB: 470 for speech and 3,022 for cleanup. After 16
  dictations it holds 1,180 MiB RSS. The resident process stays at 9 to 11 MiB.
- **Both models fit on this card**, so what happens when they do not was not seen here. The
  code's answer is the ladder: a GPU rung that cannot load or cannot generate a token is
  dropped and the server starts on the CPU, and the tray says where cleanup landed.
- `llama-server` picked the NVIDIA card by itself on this two-GPU laptop and left the Intel
  one alone, so no device is named on its command line.
- On the CPU the server holds the model twice, once copied and once mapped. Today's holds it
  once.
- GPU memory of today's runtime was not measured.

**The server dies with the resident process on every exit path** (`bench/leash.sh`, and
`bench/tray_menu.py` for the tray). With cleanup loaded, the resident process was ended by
`SIGKILL`, by `SIGTERM`, by `cadent signal quit`, and by Quit clicked in the tray's menu on
the real panel. Each time the speech worker, `llama-server` and the leash helper were gone
at the first look, 0.2 s later.

### The open items from the first report

- **The restore token and the clipboard.** KDE honours a token only for a session that asks
  for exactly what the token was granted for. A token granted with the clipboard restarts
  with the clipboard and no dialog; offered to a session without it, or the other way
  round, the desktop asks again. The token is now saved with what it was granted for, and a
  mismatch is treated as no grant: the tray says permission is needed and nothing is asked
  until "Ask my desktop". It only arises when a desktop changes what it offers.
- **A shortcut left with no key.** Fixed as far as the ADRs allow, since the desktop owns
  the binding. Cadent reads the desktop's list, says once that its shortcut has no key, and
  "Ask my desktop" then calls `ConfigureShortcuts` (GlobalShortcuts version 2), which opened
  System Settings in the nested session. Nobody was there to set the key in it.
- **The shader cache.** The NVIDIA driver keys it on the executable's name, not its path. A
  renamed worker took 8.5 s to be ready, a moved one 1.3 s, and
  `__GL_SHADER_DISK_CACHE_PATH` is honoured. So the worker's file name must stay
  `cadent-speech` across updates, and nothing else needs doing. The first prototype's cold
  starts after a new `XDG_CACHE_HOME` were the cache's location, not its key.
- **The focused app on Wayland.** Done for Plasma (above). A dictation into a window whose
  app id had a "type" override was typed through the input session in 26 ms and left the
  clipboard alone. KWin offers the protocol only to a client whose desktop file carries
  `X-KDE-Wayland-Interfaces=org_kde_plasma_window_management`, so the installed entry needs
  that line. Other compositors still answer `unknown`.
- **Typing on wlroots compositors.** Not in this slice; nothing on seven offers
  `zwp_virtual_keyboard_v1` to test it against. It was built in the fifth slice, below, as
  ADR 0007 says: probed for first and typed through there, with the RemoteDesktop portal
  beneath.

### What else was found

- **`GGML_VK_DISABLE_COOPMAT2` reaches the engine on Linux and changes nothing on this
  card.** The driver reports `matrix cores: none` for the GTX 1060, so there is nothing to
  switch off. Over 420 back-to-back runs of three lengths the Vulkan worker stayed at 176
  MiB RSS and 470 to 568 MiB of GPU memory, by clip length, with no growth.
- **A speech worker ended from outside** (`SIGTERM`) is reloaded on Vulkan inside the same
  dictation, which took 0.6 s. One that aborted (`SIGABRT`) puts the session on the CPU.
- **The downloader does not retry.** A connection reset failed the cleanup model's download
  for that run, and nothing tried again until the next start.
- **`llama-server` cannot be ended by `SIGTERM`.** It inherits the resident process's
  blocked signals. The leash uses `SIGKILL`, so nothing depends on it.
- **KWin keeps Ctrl+Alt+F1 to F12 for itself.** A chord on those keys binds and never fires.
- **KDE shows its own "exercising remote control privileges" notification** each time the
  input session starts, so once per launch.
- **`pytest` hangs when it can reach a live KDE Wayland session.** Seen again; run without
  the session it passes.

### What was exercised, and how

Nothing was typed or pasted into the real session, and nothing on it was clicked. Its
clipboard and primary selection were read before and after every run on it and did not
change.

- **A headless KWin on a private bus, with scratch `XDG_*` directories:** the Wayland tier
  end to end, the cleanup chord, the per-app override, notifications (seen as calls on that
  bus; it has no notification service), the keyless shortcut, the restore tokens. The
  RemoteDesktop grant was pre-authorised in that session's own permission store, and the
  bind dialog was accepted by a key press from a test driver.
- **A private rootful Xwayland inside it:** the X11 tier, the pill (captured as pictures),
  single instance, start at login (written to the scratch `XDG_CONFIG_HOME`, read back,
  removed), cleanup on GPU and CPU, the exit paths, the worker deaths.
- **The real session:** idle memory, launch, capture from the real microphone, and the tray
  on Plasma's own panel, read and clicked through its D-Bus menu interface only.

Not tested: GNOME, for want of `gnome-shell`; a real KDE X11 session, for want of
`kwin_x11`; wlroots compositors; a second display; a display scale other than 1; a human
at the consent dialogs or looking at the tray, the pill or a notification; recovery after
a `Closed` portal session; a GPU too small for both models; cleanup on the GPU falling to
the CPU; the settings window, which is not built here.

### Commands

```sh
bench/nest.sh bench/nest-e2e.sh <name>        # Wayland tier, grant and restart (ACCEPT, NO_PREAUTH, KEYS)
bench/nest.sh bench/wl-slice.sh               # focused app, override, cleanup chord, notifications
bench/nest.sh bench/keyless.sh                # a shortcut left with no key
bench/nest.sh bench/x11-slice.sh              # pill, single instance, start at login
bench/nest.sh bench/x11-run.sh bench/clean.sh auto|cpu
bench/nest.sh bench/x11-run.sh bench/leash.sh
bench/nest.sh bench/x11-run.sh bench/worker-death.sh
bench/bar2.sh                                 # release to text
bench/real.sh <log> CADENT_TEST_SIGNALS=1     # the live session, nothing inserted
python bench/tray_menu.py org.kde.StatusNotifierItem-<pid>-1 [word]
python bench/today_cleanup.py <model.gguf> auto|cpu bench/win/texts.txt 2
```

## Linux, third slice: the windows, two fixes, and three packages

The settings window, the wizard and the history view opened on Linux for the first time; the
hooks they owed Linux were wired; the two fixes the second slice found were made; and a
tarball, an AppImage and a pacman package were built and run in place. All of it ran on q,
not on seven, and that shapes what this section can say:

- q is Arch Linux (kernel 7.3, glibc 2.43, Plasma 6.8.3 packages, xdg-desktop-portal 1.22.1),
  a Ryzen Embedded V1500B with 31 GiB. Nobody is logged in to a desktop on it. Everything
  here ran in a session started for the purpose: `dbus-run-session` with `kwin_wayland
  --virtual`, on scratch `XDG_*` directories, as `bench/nest.sh` has it.
- q is a shared machine under load from other work. **No time in this section is evidence.**
  The two that are quoted are labelled. Memory and sizes are.
- The GTX 1060 figures stand as seven measured them. Nothing here ran on a GPU: every
  dictation was the 110M model on the CPU, from a clip (`CADENT_FAKE_MIC`), with no audio
  device opened.

### What is here

| Part | How | File |
|---|---|---|
| The desktop's looks | One `ReadAll` of the Settings portal and its `SettingChanged`: colour scheme, contrast, reduced motion, GNOME's text size, Plasma's animation speed and, for a contrast scheme, Plasma's own colours | `src/platform/desktop_settings.rs`, `settings/src/sys.rs` |
| The file dialog | The FileChooser portal, so it is the desktop's own. It cannot be waited for on Linux, so the answer arrives later as a use of the window | `src/platform/desktop_settings.rs`, `settings/src/main.rs`, `settings.rs` |
| The "Add app" list | Installed applications from the desktop files, by name, with the desktop id an override is keyed by: `desktop_files.py`, ported | `src/platform/desktop_files.rs` |
| The focused app on X11 | `WM_CLASS` resolved through the same index to a desktop id (ADR 0009), so a rule picked from that list matches; a window no desktop file answers for is still named by its class | `src/platform/x11.rs` |
| A second launch | A socket beside the lock, `cadent-rs.sock`, that the second copy knocks on; the first opens its settings window. Today's Linux adapter does the same | `src/platform/linux.rs` |
| Memory size | `/proc/meminfo`, for the model rows that are recommended or warned about | `settings/src/sys.rs` |
| The window's identity | The desktop id as the Wayland app id and as the X11 class (`WM_CLASS` reads `"", "com.mikeallisonjs.cadent-rs"`: the class is set and the instance is left empty) | `settings/src/main.rs` |
| The launcher entry | Written on first run where no package installed one (ADR 0011), with the icons, and only by a build with an identity of its own | `src/platform/linux.rs` |
| A chord Linux keeps | Ctrl+Alt with F1 to F12 is refused when recorded, pointed out when stored, and gives way to the tier's default where the desktop owns the binding | `src/keys.rs`, `src/platform/mod.rs`, `settings/src/panes/hotkeys.rs` |
| Packages | A directory of files, a `.tar.zst`, an AppImage and a pacman package under a preview's names | `packaging/linux/` |
| Bench | Every page's pixels, tree and memory; the file dialog; the looks; the packages | `bench/linux/` |

The screen's shape is the one hook left as it was: Wayland tells a client nothing of the
work area, and the map it shapes is only shown where there is an overlay to move.

### Shared code this slice changed

Each is additive, and none changes a signature another platform implements.

- `platform/mod.rs`: `raise_running()` gained its Linux branch. `on_second_launch()` is new
  and does nothing off Linux. `chord_never_fires()` is new. `runnable_combo` and
  `runnable_cleanup_combo` also give way for a chord Linux keeps; they only ever give way
  where `chords_need_key`, which is Linux on Wayland. One of their tests used
  `<ctrl>+<alt>+f9` as a chord that stands, and now uses `<ctrl>+<shift>+f9`.
- `resident.rs`: one call to `on_second_launch` after the signals are watched; the comment
  and the `allow` on `Event::Show` that said Linux could not raise it are gone; and a
  warning, at start and after a rebind, when the tier that hears every key is given a chord
  that never fires.
- `keys.rs`: `switches_console()`. `facts.rs`: `CONSOLE_CHORD_NOTE`.
- `main.rs`: `cadent desktop-entry <executable>` on Linux, which prints the launcher entry.
- `settings/src/main.rs`: on Linux, `choose_file` asks and answers later through a
  thread-local beside `NEWS`; `raise` asks the compositor for the focus; the window logs
  which display server it is on; `choose_backend` also runs on Linux, to set the X11 class.
  Off Linux `choose_backend` does what it did.
- `settings/src/settings.rs`: one use of the window, `llm_model_file`, that names a cleanup
  model's file from any pane. `sys.rs`: the Linux half, and `choose_gguf` is not compiled on
  Linux, where `choose_gguf_later` takes its place.
- `settings/src/panes/hotkeys.rs`: the chord rule above, behind `Os::Linux`.
- `packaging/licenses/supplied/`: texts for `accesskit_unix` and `accesskit_atspi_common`,
  the two crates only the Linux build links that ship none, with a row in `SOURCES.md`.
  They are the `accesskit` folder's two files, which come from the same repository.
  `packaging/notices.py` is used as it is.
- `bench/nest.sh` passes `NEST_KWIN_ARGS` to its KWin.

### The windows on Linux

All three open, as Wayland clients and as X11 clients, from the tray's commands (by their
stand-in signals), from a second launch, and by hand.

**Which backend, which renderer.** `slint` is built with one backend, `winit`, and one
renderer, software, so there is nothing to pick between at run time but the display server.
With `WAYLAND_DISPLAY` set the window is a Wayland client; with only `DISPLAY` it is an X11
one. The window says which in its log (`window: on Wayland, drawn in software`): 48
openings on Wayland and 16 on X11. Its process maps no EGL, GL or Vulkan library on either.
The markup names no font, so the text is whatever fontconfig gives the toolkit as the
default.

**X11 here is not an X11 session.** It is the window as a client of a private rootful
`Xwayland -shm` inside the same nested KWin, with no window manager, so nothing drew a
title bar and nothing was there to raise or place the window. A real X11 session is on the
list for seven.

**Memory**, the window's process alone, from `/proc/<pid>/smaps_rollup` three seconds after
it opened (`bench/linux/pages.sh`, `mem.sh`). MiB.

| | Resident | Proportional | Anonymous | Openings |
|---|---|---|---|---|
| Settings, Wayland, accessibility off | 26.5 to 27.8 | 21.4 to 22.6 | 4.3 to 4.7 | 7, one to a pane |
| Settings, Wayland, accessibility on | 26.9 to 28.4 | 21.9 to 23.1 | 4.4 to 5.0 | 14 |
| History, Wayland, off, then on | 26.8 to 26.9, then 27.2 to 27.8 | 21.7 to 21.8, then 22.1 to 22.7 | 4.0 to 4.3 | 3, then 6 |
| Wizard, Wayland, off, then on | 25.0 to 25.5, then 25.3 to 25.9 | 19.9 to 20.4, then 20.2 to 20.9 | 4.0 to 4.2 | 6, then 12 |
| Settings, X11, accessibility on | 28.0 to 29.7 | 21.1 to 22.8 | 4.5 to 5.1 | 7 |
| After its tree was read over AT-SPI | up to 0.2 more | | | 32 |
| One of two windows of one Cadent, which share the executable's pages | 25.0 to 28.7 | 13.6 to 15.1 | 4.1 to 4.7 | 4 |
| After close | nothing: the process is gone | | | |

Every row was taken three times, as this branch was brought up to date with the other two
threads' work, and the three agree to 0.4 MiB; the last is the one shown.

The research note's figure for `slint` in software on this same machine is 22 MiB resident
and 17 MiB proportional, for one window with a label and a button
(`native-host-language.md` §3). The real windows are 3 to 6 MiB above it. Most of either
figure is the executable itself, mapped: the window allocates 4 to 5 MiB. The executable is
22.8 MiB, against 12.5 MiB on Windows and 13.7 MiB on macOS; what makes it larger was not
taken apart. It carries both display servers' code, and two versions of the D-Bus library:
the accessibility bridge's, and this crate's for the portals.

**Evidence**, in `docs/research/settings-window/linux/`: 16 pages in dark and light, each
written by the window itself as a Wayland client (`CADENT_UI_SNAPSHOT`); the same 16 as X11
clients in `x11/`, each the X server's own picture of its screen; and the tree of each page
in `atspi/`, read over the accessibility bus with `gi`'s Atspi and no screen reader.
Nothing took a picture of the Wayland screen: KWin's screenshot plugin crashed the nested
compositor, as "What went wrong on q" has it.

**The AT-SPI trees.** The accessibility bus of a session with no systemd of its own could
not start its registry, so `at-spi2-registryd` was started by hand in the nested session.

- **Every control has a name, and every one can take the keyboard.** Over the 16 pages: 39
  buttons, 49 page tabs, 9 combo boxes, 5 check boxes, 5 list boxes with 15 list items, 6
  entries and 2 spin buttons. All but the entries and the spin buttons, which are edited and
  not pressed, offer a click action. A row's second line is its control's description on
  every combo box and spin button and on four of the five check boxes; a button is named by
  its caption and has none.
- The sidebar is a page tab list of seven page tabs; a spin button has a value and its
  limits; a selected tab says so.
- **A combo box does not say which row is chosen.** Its name is its row's title, and it
  offers AT-SPI's Selection interface with no children, no text and no attributes, so
  nothing in the tree carries the chosen row's words. UI Automation has them as its value
  and macOS as the pop-up button's value.
- The level meter is a progress bar named "Microphone level", with a value from 0 to 100,
  since the macOS thread gave it a role. The wizard's status line is a label with no name
  while it is empty: the only six elements in the 16 trees without one.
- **A window that is given no frames does not update its tree.** After the sidebar was
  used, a window under a compositor that was presenting nothing kept the old pane's
  elements, with the new pane's words on some of them. Under the same KWin compositing
  normally the tree was the new pane's. It was a nested session's artefact here; a real
  window that is fully covered would be in the same state until it is seen again.

**What was exercised, with no key and no pointer sent anywhere.** Where a window was worked,
it was through AT-SPI's own actions on the nested session's accessibility bus
(`bench/linux/atspi_act.py`).

- **The file dialog** (`bench/linux/file-dialog.sh`): "Choose a file…" on the Speech pane
  opened KDE's own dialog, titled "Choose a cleanup model", in `models/llm`, filtered to
  GGUF. The window went on answering while it was open. A file with a space in its name was
  named in the dialog's field, Open was pressed, and `config.json` had `llm_model_path`.
- **The looks follow the desktop while the window is open** (`bench/linux/looks.sh`):
  Plasma's colour scheme was changed under an open window and the window changed with it
  (`x11/follows-*.png`). Plasma's portal publishes `color-scheme`, `contrast` and
  `reduced-motion` itself, and its `kdeglobals` groups, colours included, as
  `org.kde.kdeglobals.*`.
- **A second launch** raised the open settings window and opened no second one, in every
  package's smoke test.
- **A chord Linux keeps** (`bench/linux/checks.sh`): with `<ctrl>+<alt>+f9` in
  `config.json`, the Wayland tier asked for `<ctrl>+<cmd>+space` and the pane said the file
  names a chord a desktop shortcut cannot use; the X11 tier kept the chord, warned in its
  log, and the pane says Linux keeps it (`x11/hotkeys-console-chord-x11.png`).

Keys sent to the windows, their buttons pressed, a contrast setting and GNOME's text size
came in the fifth slice, below.

### The two fixes

- **`X-KDE-Wayland-Interfaces=org_kde_plasma_window_management`** is in the launcher entry,
  whoever writes it: the app on first run, or a package, both from `launcher_text`. **It
  could not be shown to matter on q.** The nested KWin offered the protocol to the resident
  process with the line, with an entry lacking the line, and with no entry at all
  (`focused app from the compositor` in all three). So the gate seven met is not one this
  session has, and whether the line opens it is for seven to see.
- **Ctrl+Alt with F1 to F12.** Refused by the recorder's rule, on Linux only, with the
  reason (the fifth slice has what an X server does with those keys before the recorder
  sees them); pointed out in the Hotkeys pane and warned about at start where the tier
  hears every key;
  and where the desktop owns the binding, replaced for the run by the tier's default, as a
  chord with no key already was. Shift with it is left alone, and so is F13 and above: the
  keymap switches consoles on Ctrl+Alt and a console key, at any state of Super, and not
  with Shift held.

### Three packages, built and not installed

`packaging/linux/build.sh` assembles a directory of files from binaries that are already
built, makes the tarball, and, given `appimagetool` and a runtime file, the AppImage.
`packaging/linux/PKGBUILD` repacks the tarball. Nothing was installed, signed or published;
`makepkg` ran with neither `-i` nor `-s`.

```sh
. packaging/linux/identity.env
cargo build --release --workspace
packaging/linux/build.sh <target>/release <unpacked llama.cpp Ubuntu Vulkan build> <out> 0.0.0
cp packaging/linux/PKGBUILD <out>/cadent-rs-0.0.0-x86_64.tar.zst <dir> && cd <dir> && makepkg
```

The identity is compiled in, as the Windows preview's data folder is, because a launcher
that set variables would not be the executable KWin and the portal look up.

| | Today's Cadent | The Rust preview |
|---|---|---|
| Desktop id: launcher entry, window app id, portal grants, notifications | `com.mikeallisonjs.cadent` | `com.mikeallisonjs.cadent-rs` (`CADENT_APP_ID`) |
| Launcher name | Cadent | Cadent (Rust preview) (`CADENT_APP_NAME`) |
| Data folder | `$XDG_DATA_HOME/Cadent` | `$XDG_DATA_HOME/Cadent Rust` (`CADENT_DATA_NAME`) |
| Command and install folder | `cadent`, `/opt/cadent` | `cadent-rs`, `/opt/cadent-rs` |
| Package | `cadent-bin`, which provides and conflicts with `cadent` | `cadent-rs-preview-bin`, which does neither |
| Files | `Cadent-<version>-x86_64.AppImage`, `cadent-<version>-x86_64.tar.zst` | `Cadent_Rust-<version>-x86_64.AppImage`, `cadent-rs-<version>-x86_64.tar.zst` |
| Lock, socket, login entry | `cadent.lock`, `cadent.sock`, `com.mikeallisonjs.cadent.desktop` | `cadent-rs.lock`, `cadent-rs.sock`, `com.mikeallisonjs.cadent.rs-prototype.desktop` |

A build without `identity.env` still goes by today's desktop id, as it did, and for that
reason writes no launcher entry: today's Cadent keeps that file pointed at itself, and the
two would take turns. The speech worker keeps the name `cadent-speech`, which the NVIDIA
shader cache is keyed on.

| Part | Files | Unpacked |
|---|---|---|
| Resident process (`cadent-rs`) | 1 | 6.2 MiB |
| Speech worker (`cadent-speech`, with the engine and Vulkan) | 1 | 50.9 MiB |
| Windows (`cadent-settings`) | 1 | 22.8 MiB |
| `llama-server` b13842, Ubuntu Vulkan build (22 of its files: the server, the libraries it names, 14 CPU variants, the Vulkan backend) | 22 | 61.0 MiB |
| Licences, from `packaging/notices.py`: 317 crates, 11 of them with a supplied text, and `llama-server`'s | 586 | 2.9 MiB |
| Launcher entry and icons, for a package to install | 4 | under 0.1 MiB |
| **All of it** | **615** | **143.8 MiB** |

| | Size | Beside it |
|---|---|---|
| `cadent-rs-0.0.0-x86_64.tar.zst` (zstd 19) | **34.5 MiB** | The Windows installer is 28.4 MiB over 132.6 MiB of files; the macOS disk image is 30.5 MB over a 64.6 MiB bundle |
| `Cadent_Rust-0.0.0-x86_64.AppImage` (squashfs, zstd at its default level) | **47.6 MiB** | |
| `cadent-rs-preview-bin-0.0.0-1-x86_64.pkg.tar.zst` (makepkg's default zstd) | **46.8 MiB**, 143.8 MiB installed | |
| Today's v0.8.0 | no Linux file was published with it | Windows 107 MB, macOS 119 MB |

The Linux directory is the largest of the three because `llama-server` ships 14 CPU
variants here and the speech worker carries the engine with its Vulkan shaders. No model
ships, as on the other two.

**What each needs from the system.** Linked libraries are from `readelf -d`; the rest is
what each process had mapped while it ran, from `/proc/<pid>/maps`. Arch is what q has.
Ubuntu's names are read from the archive's `Contents-amd64` for 24.04 and 26.04, and
Fedora's from the Fedora 45 repository's metadata. **Neither was installed or run.**

| | Arch, CachyOS (on q) | Ubuntu LTS (read) | Fedora 45 (read) |
|---|---|---|---|
| Everything: `libc`, `libm`, `libgcc_s` | `glibc`, `gcc-libs` | `libc6`, `libgcc-s1` | `glibc`, `libgcc` |
| The three executables: `libasound.so.2` (the windows too, for the level meter) | `alsa-lib` | `libasound2t64` | `alsa-lib` |
| Speech worker and `llama-server`'s Vulkan backend: `libvulkan.so.1`, `libstdc++.so.6` | `vulkan-icd-loader`, `gcc-libs` | `libvulkan1`, `libstdc++6` | `vulkan-loader`, `libstdc++` |
| `llama-server`: `libgomp.so.1`, `libssl.so.3`, `libcrypto.so.3` | `gcc-libs`, `openssl` | `libgomp1`, `libssl3t64` | `libgomp`, `openssl3-libs` |
| Windows, linked: `libfontconfig.so.1`, and through it `libfreetype.so.6` | `fontconfig`, `freetype2` | `libfontconfig1`, `libfreetype6` | `fontconfig`, `freetype` |
| Windows, loaded on either display server: `libxkbcommon.so.0`, `libX11.so.6`, `libX11-xcb.so.1`, `libxcb.so.1` | `libxkbcommon`, `libx11`, `libxcb` | `libxkbcommon0`, `libx11-6`, `libx11-xcb1`, `libxcb1` | `libxkbcommon`, `libX11`, `libX11-xcb`, `libxcb` |
| Windows and resident process, on Wayland: `libwayland-client.so.0` | `wayland` | `libwayland-client0` | `libwayland-client` |
| Windows, on X11: `libxkbcommon-x11.so.0`, `libxcb-xkb.so.1`, `libXcursor.so.1`, `libXi.so.6`, `libXext.so.6`, `libXfixes.so.3`, `libXrender.so.1` | `libxkbcommon-x11`, `libxcb`, `libxcursor`, `libxi`, `libxext`, `libxfixes`, `libxrender` | `libxkbcommon-x11-0`, `libxcb-xkb1`, `libxcursor1`, `libxi6`, `libxext6`, `libxfixes3`, `libxrender1` | `libxkbcommon-x11`, `libxcb`, `libXcursor`, `libXi`, `libXext`, `libXfixes`, `libXrender` |
| At run time, by D-Bus | `xdg-desktop-portal` and a backend; `at-spi2-core` for a screen reader | the same | the same |

- **The glibc floor of these files is 2.43, which is q's.** Three maths functions set it
  (`log10f` in all three executables, `acosf` and `atan2f` in the windows'); nothing else
  they use is newer than 2.39. Ubuntu 24.04 has 2.39, 26.04 has 2.43 and Fedora 45 has
  2.44, so what was built here would not start on 24.04. ADR 0011's floor is 2.39 from an
  `ubuntu-24.04` runner, and a release build belongs there. `llama-server` and its
  libraries as published need 2.34.
- **The speech worker needs the Vulkan loader to start at all**, on the CPU rung too. Windows
  met the same and now loads the library late (`7c93342`); on Linux the worker is still
  linked against it, so it is a dependency of the package. With `stt_device` `cpu` the
  worker still loaded the loader and, through it, the NVIDIA and Mesa drivers.
- Fedora 45 has `libssl.so.3` in a compatibility package. `llama-server` is linked against
  it, so a release that outlives OpenSSL 3 in the distributions needs `llama-server` built
  here, or a newer published one.

**Smoke tests** (`bench/linux/smoke.sh`), each inside the nested session on a scratch data
directory, with nothing inserted anywhere (`CADENT_ONLY_APP`):

| | Tarball, Wayland | Tarball, X11 | AppImage | pacman package, unpacked to scratch |
|---|---|---|---|---|
| Found its worker and its windows beside it | yes | yes | yes, under `/tmp/.mount_*` | yes |
| Wrote its launcher entry, with the KWin line | yes, `Exec=` the executable | yes | yes, `Exec=` the AppImage's own file | no, and rightly: the package's entry was on `XDG_DATA_DIRS` |
| Registered with the portal under the preview's id | yes | yes | yes | **no**: the package's entry names `/opt/cadent-rs/cadent-rs`, which is not there unless it is installed, so the portal found no such app |
| Fetched the 110M model through its own downloader (135 MB, checked) | yes, once; the others found it | | | |
| Dictated the clip on the CPU | "And so my fellow Americans, ask not what your country can do for you. Ask what you can do for your country." in all four | | | |
| Settings by the tray's signal; a second launch raised it; history as a second process | yes | yes | yes | yes |
| `llama-server --version` from inside it | b13842 | b13842 | b13842 | b13842 |
| Quit: nothing left running, nothing left mounted | yes | yes | yes | yes |

The resident process of the packaged build, read once in each run and not sampled over
time as seven's was: 7.0 MiB resident (4.5 proportional, 0.4 anonymous) as it starts, and
9.8 to 10.2 MiB (7.0 to 7.4, 1.7 to 1.8) once the worker is loaded beside it, over twelve
runs.

Nothing was installed, by the limits q is under: `/usr/bin/cadent-rs`, the system-wide
entry and its icons were read from the package's file list. `llama-server` said its version
here; it cleaned a dictation in the fifth slice, below.

### What a Linux Rust build would ask of the release workflow

Written down, not made. No release, signing, Store or tag workflow was touched.

1. **A build job on `ubuntu-24.04`, pinned by name**, as ADR 0011 has it for the Python app,
   so the glibc floor is 2.39. What was built on q needs 2.43. `rust.yml`'s `package` job,
   which the other two threads added while this was written (`846a30f`, `de82a8f`), builds
   an unsigned package as a run artifact. The fourth slice gave it a Linux row, which runs
   steps 2 to 5 and uploads the tarball and the AppImage.
2. **The Vulkan build of the speech worker.** `rust.yml` builds without it. The job needs
   Vulkan-Headers and SPIRV-Headers (header-only; here both were installed to a prefix from
   the `vulkan-sdk-1.4.363.0` tags), `glslc`, CMake, a C++ compiler, and the packages
   `rust.yml` already installs (`libasound2-dev`, `libfontconfig1-dev`, `libxkbcommon-dev`).
   Ubuntu 24.04's own `glslc` is from 2023, so the CI row takes it from the pinned Vulkan
   SDK.
3. **`. packaging/linux/identity.env`** before `cargo build --release --workspace --locked`,
   for as long as the preview ships beside the Python app. A build that replaces it drops
   the file and goes by today's names.
4. **`llama-server`**: fetch the pinned llama.cpp release's `ubuntu-vulkan-x64` archive and
   check its SHA-256, as here (b13842,
   `0a772665022f125b53fbbdbeec3c20e70b6cc033e94c3af75eddfba43e530495`). GitHub publishes the
   digest with the asset.
5. **`packaging/linux/build.sh`** with `appimagetool` and the type-2 runtime, both fetched
   by pinned release and checked: here 1.9.1
   (`ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0`) and runtime 20251108
   (`2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d`). `appimagetool`
   fetches a runtime by itself when it is not handed one, and that download is not pinned.
   `appimagetool` is itself an AppImage: on a runner it needs FUSE or
   `--appimage-extract-and-run`, which is what `build.sh` passes.
6. **A version.** `build.sh` takes it from `rust/Cargo.toml` unless it is given one, and the
   tarball's and the AppImage's names carry it. It says 0.0.0 until a release sets it; the
   PKGBUILD's `pkgver` is set by hand with it.
7. **A tag of its own**, as the other two proposals have it (`rust-v*`), so that
   `tag-release.yml` and the Python app's build do not match it, published as a prerelease.
8. **The PKGBUILD's source** becomes the release's tarball with its checksum, and it is
   pushed to the AUR by hand, as today's is. A real `cadent-rs` package name would need
   choosing: `-preview-bin` is a prototype's.
9. **No signing.** Today's Linux files are not signed. A detached signature or published
   checksums beside the files would be new work, and is not proposed here.
10. **Decided since this was written**: `slint` ships under its royalty-free licence, with
    its three texts in every package; the Linux worker loads the Vulkan loader late, as the
    Windows one does. **Still to decide**: how a tester's settings reach the preview, which
    starts with a data folder of its own. The Windows thread's `cadent-speech bring-over`
    (`81fb0c8`) is the candidate; the CI row starts it on the runner, where it finds
    nothing of Cadent's to bring.

### What went wrong on q

- **KWin's screenshot plugin crashed the nested compositor**, twice, when Spectacle asked it
  for a picture while KWin was drawing in software (`KWIN_COMPOSE=Q`, and again with Mesa
  forced). The first crash took the nested session's portal with it, and **nine core dumps
  were stored in `/var/lib/systemd/coredump`**, 15.8 MiB, owned by root: one of
  `kwin_wayland`, one of `spectacle`, one of `plasma-apply-colorscheme` and six of
  `xdg-desktop-portal-kde`. They are still there. Every later run set `ulimit -c 0`; the
  second crash left eleven entries in the journal and no file.
- **The nested KWin used the Quadro**, by its own default, for the first two runs of this
  slice and for one deliberate check of a tree after a pane change. Every other run set
  `KWIN_COMPOSE=Q`. The card's memory read 288 MiB before and after.
- **`ksecretd` and `plasma_waitforname` outlived the nested session**, started on its bus by
  the portal and by a notification. `bench/linux/reap.sh` ends what carries the nest's own
  `XDG_RUNTIME_DIR`, and nothing else, after every run.
- **A private Xwayland needs `-shm`** under a KWin that is not compositing on a GPU: without
  it KWin refused its buffers and it exited.
- **`packages.ubuntu.com` was serving an expired certificate**, so Ubuntu's names came from
  the archive's `Contents` files instead.
- The speech worker loaded the GPU drivers on the CPU rung, as above. It ran nothing on the
  GPU.

### For seven

The list of what needs the laptop or a person is kept current at the end of this file,
under "Linux: the list for seven".

### Commands

```sh
export CADENT_SCRATCH=<scratch>; ulimit -c 0; export KWIN_COMPOSE=Q KDE_DEBUG=1
bench/nest.sh bench/linux/pages.sh <out>                 # 16 pages, dark and light, trees, memory
X11=1 bench/nest.sh bench/linux/pages.sh <out> dark      # the same as X11 clients
A11Y=0 bench/nest.sh bench/linux/pages.sh <out> dark     # memory with accessibility off
bench/nest.sh bench/linux/file-dialog.sh                 # the portal's file dialog, answered
bench/nest.sh bench/linux/looks.sh <out>                 # the colour scheme changed under an open window
bench/nest.sh bench/linux/checks.sh <out>                # the console chord on both tiers; mapped libraries
bench/nest.sh bench/linux/smoke.sh <cadent-rs> <name>    # a package run in place (X11=1 for the X11 tier)
bench/linux/reap.sh                                      # after each: end what the nest left running
```

`pages.sh` and `smoke.sh` read `bin/` and `clips/jfk.wav` under `CADENT_SCRATCH`. The clip is
whisper.cpp's sample at `v1.7.6`, git blob `3184d372cd2f8b804d3a540c70ec50d927b335d2`.

## Linux, fourth slice: no loader needed, a build in CI, the tray, and the megabytes

Everything here ran on q again, in the nested session of the third slice, with `ulimit -c 0`
and `KWIN_COMPOSE=Q` on every run. No time is quoted. No model ran on a GPU.

### What is here

| Part | How | File |
|---|---|---|
| The speech worker without a Vulkan loader | The worker defines the four Vulkan functions the engine names and loads the loader itself, the first time one is called. With no loader the two that look a function up find none, as the Windows stand-ins answer | `src/platform/late_vulkan.rs`, `src/bin/cadent-speech.rs`, `build.rs` |
| A Linux row in the `package` job | `ubuntu-24.04`: the tarball and the AppImage as artifacts of the run, and a check of what the executables need | `.github/workflows/rust.yml`, `packaging/linux/needs.sh` |
| "About Cadent…" in the tray | Under "History…", as on the other two; it opens the settings window on its About page | `src/tray/sni.rs` |
| A click on a notification | Every notification carries the `default` action, and a click is heard for ten minutes; the loop then opens what the last notice led to | `src/platform/linux.rs` |
| A rule learned on X11 | ADR 0007 has the X11 tier learning a paste rule when typing fails. The resident process only did so on Windows | `src/resident.rs` |
| A drop-down's chosen row, for AT-SPI | The row's words are an element inside the drop-down, on Linux only | `settings/ui/controls.slint`, `theme.slint`, `settings/src/bridge.rs` |
| A parent for the file dialog, on X11 | The window's id, as the portal wants it (`x11:<id>`) | `settings/src/main.rs`, `sys.rs` |
| Both halves of `WM_CLASS` | `"cadent-settings", "<desktop id>"`; the Wayland app id is the desktop id as before | `settings/src/main.rs` |
| Packed relocations | One linker argument in all three executables | `build.rs`, `settings/build.rs` |

### Shared code this slice changed

- `platform/mod.rs`: `on_second_launch(Fn())`, which the third slice added, is now
  `on_asked(Fn(Asked))`, with `Asked::Settings`, `About` and `Notice`. It still hears
  nothing off Linux.
- `resident.rs`: the one call site of that; `learn_from` learns on Windows and, on Linux, on
  the tier that hears every key, where it was Windows alone; the comment on
  `Event::NoticeClicked` names Linux.
- `src/bin/cadent-speech.rs`: a module compiled on Linux with the `vulkan` feature only.
- `build.rs`, `settings/build.rs`: link arguments on Linux only. The Windows and macOS
  branches are as they were.
- `settings/ui/theme.slint`: one property, `chosen-row-is-an-element`, false by default.
  `controls.slint`: the drop-down's spoken words are a property of their own, and an
  element with those words is added inside it where the property is true. `bridge.rs`
  sets it on Linux. Nothing changes in the Windows or macOS trees.
- `settings/src/main.rs`: the window is named through `winit` alone and no longer through
  `slint::set_xdg_app_id`, which left the X11 instance empty; the display-server probe also
  gives the dialog's parent.
- `.github/workflows/rust.yml`: a third row of the `package` matrix and six steps, each
  under `if: matrix.system == 'linux'`. The other rows' steps are untouched.

### Starting without a Vulkan loader

The engine uses Vulkan through a table it fills from one function, `vkGetInstanceProcAddr`,
and names three more outright. Linked the ordinary way that put `libvulkan.so.1` among the
libraries the worker needs, and ELF has no late loading to ask the linker for, as Windows
has. So the worker defines those four itself. Each asks `late_vulkan::loader()`, which
loads `libvulkan.so.1` the first time and hands on the loader's own function. With every
name defined in the executable, the linker takes nothing from the loader and leaves it out
of what the worker needs. `build.rs` also keeps the four out of what the executable
publishes, or the loader, once loaded, could find the worker's in place of its own.

What it shares with Windows is the rule and the switch, not code: where the loader is
missing the two lookups return no function, the engine says "Vulkan 1.2 required" and has no
Vulkan backend, the GPU rung fails as it does with no driver, and the ladder goes on to the
CPU. `CADENT_TEST_NO_VULKAN` makes the loader count as missing on a machine that has it.

Shown on q by this process's environment alone (`bench/linux/vulkan.sh`); no file of the
system was moved, renamed or shadowed:

| | The worker needs | The worker had mapped | What happened |
|---|---|---|---|
| Before | `libstdc++`, `libm`, `libvulkan.so.1`, `libasound`, `libgcc_s`, `libc` | | would not start without the loader |
| Now, `readelf -d` | `libstdc++`, `libm`, `libasound`, `libgcc_s`, `libc`; it publishes no Vulkan function | | |
| `CADENT_TEST_NO_VULKAN`, `stt_device` `auto` | | no Vulkan or driver library at all | "Gpu did not come up", then the model on the CPU and the clip dictated |
| `VK_DRIVER_FILES` naming no driver, `auto` | | `libvulkan.so.1` and no driver | the same |
| As q is, `stt_device` `cpu` | | the loader and NVIDIA's driver | the engine listed "1 Vulkan devices: Quadro P400" through the worker's four, and ran on the CPU |

q's only Vulkan device is the greeter's Quadro, which was left alone, so a model run on a
GPU through those four functions is on the list for seven. A process that sees no loader
file at all, and `llama-server` with its Vulkan backend unable to load
(`libggml-vulkan.so`, a library of its own that names the loader), were both run in the
fifth slice, below. `packaging/linux/needs.sh` fails a package whose worker is linked
against the loader, which is what a later engine naming a fifth function would do.

The pacman package no longer depends on `vulkan-icd-loader`; it is an optional dependency.

### The Linux row of the `package` job

`rust.yml`'s `package` job has a third row, `linux` on `ubuntu-24.04`, named and not
`ubuntu-latest`, because the runner's glibc is the floor of what it builds (ADR 0011: 2.39;
what q builds needs 2.43). Its steps: the build dependencies `rust.yml` already installs;
the Vulkan SDK 1.4.370.0 for Linux, the version the Windows row uses, checked against
LunarG's published SHA-256 and unpacked into the runner's temporary folder (Ubuntu 24.04's
own `glslc` is from 2023); llama.cpp b13842's `ubuntu-vulkan-x64` archive, `appimagetool`
1.9.1 and the type-2 runtime 20251108, each checked against its published SHA-256;
`cargo build --release --locked --workspace` with `packaging/linux/identity.env`; then
`packaging/linux/build.sh`. `needs.sh` then prints what each executable needs and fails
the job if the glibc floor is above 2.39 or the worker is linked against the Vulkan loader,
and the worker is started once on the runner as it is. The tarball and the AppImage are
uploaded as the run's artifact, `cadent-rust-preview-linux-unsigned-<sha>`, kept two weeks.
Nothing is released, tagged, signed or published, no secret is read, and no other workflow
was touched.

The row could not be tried on q. Its first run is the push that carries it, and what that
run did is at the end of this section.

**The pacman package is not built in CI.** It is a repack of that tarball by `makepkg` on
Arch, and takes from it: the directory of files as it stands, into `/opt/cadent-rs`; the
launcher entry and the three icons the tarball carries under `share/`, into `/usr/share`;
`licenses/Cadent-LICENSE.txt`, into `/usr/share/licenses`; and, once there is a release,
the tarball's URL and SHA-256 for `source` and `sha256sums`, and its version for `pkgver`.
It adds a link, `/usr/bin/cadent-rs`, and its dependency lists. A tarball built on the
runner is what a real package should repack: one built on q asks for q's glibc.

### Notices

The Linux packages take their `licenses` folder from the Windows thread's
`packaging/notices.py`, called with the Linux target and the unpacked `llama-server`: 317
crates, 11 of them with a text supplied by hand and none without one, and `llama-server`'s
three texts. Two of the supplied texts are Linux's own, for `accesskit_unix` and
`accesskit_atspi_common`. 586 files, 2.9 MiB.

### The tray, and a click on a notice

- **"About Cadent…"** is in the Linux tray's menu, where `cadent-settings` is beside the
  executable. The menu, read over its D-Bus interface on q: the status line, "Clean up
  transcripts (AI)", "Pause dictation", "Settings…", "History…", "About Cadent…", "Start at
  login", "Quit". Clicked through that interface, it opened the settings window on About,
  with `slint`'s `#MadeWithSlint` image and "Open the licences folder" in its tree
  (`docs/research/settings-window/linux/tray/`). This keeps the royalty-free licence's
  option (a) open on Linux as on the other two. The licence is still Mike's to choose.
- **A click on the "learned" notification opens App overrides on the rule.** Cadent talks
  to `org.freedesktop.Notifications` directly, not to the notification portal, as ADR 0014
  and the second slice have it. That interface has actions: every notification now carries
  `default`, which is what a click on its body invokes, and the thread that sent it waits
  for `ActionInvoked` or `NotificationClosed`.
- **The notice it leads from did not exist on Linux.** The resident process learned a rule
  only on Windows. ADR 0007 has the X11 tier learn too, because an XTEST error is a typing
  failure that can be detected, and the settings window already said so on X11. It now
  learns there; the Wayland tiers do not, as the ADR has it.
- Shown on q (`bench/linux/tray.sh`), on the X11 tier inside the nested session, with
  typing made to fail (`CADENT_TEST_TYPING_FAILS`): the paste landed in a text box the
  script opened (a `kdialog` on the private X server, read back through its accessibility
  tree), the rule for `kdialog` was written to `config.json`, the notice was sent with the
  action and the preview's desktop id, and on the click the settings window showed App
  overrides with the row "kdialog, Paste it, learned" selected.
- **The notification service was a stand-in** (`bench/linux/notice_server.py`): the nested
  session has none, since Plasma's lives in its shell. What a real service does is for
  seven. Two things it needs to be true: the service has `actions` among its
  capabilities, which the specification leaves to each service; and the window that opens
  may be given the focus. A click hands the app an activation token (the specification's
  `ActivationToken` signal) that Wayland compositors want before they raise a window. Cadent does not
  pass that token on to the window, so on Wayland the window may open behind and ask for
  attention instead. Passing it is the next step, and needs a real compositor to show.

### Where `cadent-settings`' megabytes are

22.8 MiB here against 12.5 on Windows and 13.7 on macOS. Taken apart from an unstripped
build of the same profile (`nm --size-sort`, each symbol put with its crate, crates put in
families), with the sections from `size -A` of the stripped file:

| | MiB |
|---|---|
| Unicode, shaping, fonts and text layout (`skrifa`, `read_fonts`, `harfrust`, `zeno`, `parley`, `fontique`, ICU) | 2.6 |
| Rust's `std`, `core`, `alloc`, hashing and logging | 2.6 |
| **D-Bus, twice**: `zbus` 5 with its own executor for the accessibility bridge, and `zbus` 6 for the portals | 2.4 |
| Image decoders the windows never use at run time, and SVG: JPEG (0.6), WebP, GIF, PNG, `usvg`, `tiny-skia` | 2.2 |
| The toolkit itself (`i-slint-core`, the software renderer, the `winit` backend) | 1.5 |
| **Windowing for two display servers**: `winit`'s X11 and Wayland halves, `smithay-client-toolkit`, `x11rb`, `wayland-client`, a title bar drawn by the client for desktops with none | 1.4 |
| Cadent's library as far as the windows use it, SQLite (1.0) included | 1.2 |
| The windows' own code and compiled markup | 1.0 |
| The accessibility bridge (`accesskit`, AT-SPI) | 0.5 |
| Constants with no name of their own: tables, strings, compiled markup data | 3.4 |
| C and unnamed code | 0.5 |
| **Unwind tables** (`.eh_frame`) | 1.2 |
| **The relocation list** (`.rela.dyn`) | 0.9 |

No one thing is the cause. What Linux has that the other two do not is in bold: about 6
MiB of the 9 to 10 MiB difference. The rest was not found; the Windows file could not be
taken apart here. Link settings are the same on all three (`opt-level` 2, thin LTO,
`panic = "abort"`, stripped).

Done, because it was one line and costs nothing: **the relocation list is packed**
(`-z pack-relative-relocs`), in all three executables. glibc reads that form from 2.36,
under ADR 0011's floor.

| | Before | Now |
|---|---|---|
| `cadent-settings` | 22.8 MiB | **21.9 MiB** |
| `cadent` | 6.2 MiB | 5.9 MiB |
| `cadent-speech` | 50.9 MiB | 50.3 MiB |
| Settings window, Wayland, accessibility off: resident, proportional | 26.5 to 27.8, 21.4 to 22.6 MiB | **25.4 to 26.7, 20.3 to 21.6 MiB** |
| Resident process with the worker loaded: resident, proportional | 9.8 to 10.2, 7.0 to 7.4 MiB | 9.5 to 9.8, 6.8 to 7.0 MiB |

Two more builds were made and measured, and neither was kept:

| | `cadent-settings` built that way | Why it was not kept |
|---|---|---|
| The window's portal connection compiled out | 20.4 MiB | It shows what the second D-Bus library weighs. Having the window use the one the accessibility bridge links means the Settings and FileChooser code a second time, against `zbus` 5 |
| Everything at `opt-level = "s"` | 17.5 MiB | The profile is shared by all three systems and by the software renderer, and q cannot time a renderer |

Memory follows the mapped file, as the brief says: the window's resident size fell by what
the file lost.

### Smaller items

- **A drop-down's chosen row** is in the AT-SPI tree: `combo box "Theme"` holds
  `label "Follow system"`. All nine drop-downs of the 16 pages have one. No screen reader
  was started; Orca is on the list for seven.
- **A parent for the file dialog**: on X11 the portal is asked with `x11:200003`, the
  window's own id, seen on the nested bus with `dbus-monitor`. That KDE then keeps the
  dialog over the window could not be seen: the nested session's portal is a Wayland
  client and the window was on a private X server. On Wayland the portal wants a handle
  from `xdg-foreign`; the window exports its surface for one since the fifth slice, below.
- **`WM_CLASS`** reads `"cadent-settings", "com.mikeallisonjs.cadent-rs"`, and the Wayland
  app id is `com.mikeallisonjs.cadent-rs` (`WAYLAND_DEBUG`).

### Measured again

The third slice's figures, taken once more on this slice's build (`bench/linux/pages.sh`,
`smoke.sh`). MiB, from `/proc/<pid>/smaps_rollup`.

| | Resident | Proportional | Anonymous | Openings |
|---|---|---|---|---|
| Settings, Wayland, accessibility off | 25.4 to 26.7 | 20.3 to 21.6 | 4.3 to 4.7 | 7 |
| Settings, Wayland, accessibility on | 26.0 to 27.6 | 20.9 to 22.4 | 4.4 to 5.0 | 14 |
| History, Wayland, off, then on | 25.7 to 26.1, then 26.3 to 26.9 | 20.6 to 20.9, then 21.2 to 21.7 | 4.1 to 4.3 | 3, then 6 |
| Wizard, Wayland, off, then on | 24.2 to 24.5, then 22.9 to 25.1 | 19.0 to 19.5, then 17.9 to 20.0 | 4.0 to 4.2 | 6, then 12 |
| Settings, X11, accessibility on | 27.3 to 28.6 | 20.5 to 21.8 | 4.5 to 5.1 | 7 |

| | Third slice | Now |
|---|---|---|
| The directory of files | 143.8 MiB, 615 files | 142.1 MiB, 615 files |
| `cadent-rs-0.0.0-x86_64.tar.zst` | 34.5 MiB | 34.3 MiB |
| `Cadent_Rust-0.0.0-x86_64.AppImage` | 47.6 MiB | 47.4 MiB |
| `cadent-rs-preview-bin-0.0.0-1-x86_64.pkg.tar.zst` | 46.8 MiB | 46.5 MiB |

All four smoke tests of the third slice passed again on this build, with the same answers,
the unpacked pacman package's portal registration included: still refused, for the same
reason.

### What went wrong on q

- **A build compiled half-written code.** A background build for the size analysis
  reached the library while it was being edited and failed; it was run again.
- **A background build of mine was stopped by me**: the unwind-tables experiment, once
  the section size had already answered it. Nothing else's was touched.
- **My first measure of the second D-Bus library was wrong.** It left the connection
  reachable, so the library stayed linked, and read 21.7 MiB. Compiled out properly it is
  20.4 MiB.
- A dialog asked for before its window existed named no parent; it now waits up to two
  seconds to learn which window it is over.
- The "Running apps" drop-down, with nothing chosen, first got an element with no name
  inside it. The element is now only there when a row is chosen.
- No core file was stored, and the nested KWin did not use the Quadro, in any run of this
  slice. The speech worker asked NVIDIA's driver for its list of devices once, in the run
  made to show the loader is reached.

### Commands

```sh
export CADENT_SCRATCH=<scratch>; ulimit -c 0; export KWIN_COMPOSE=Q KDE_DEBUG=1
bench/nest.sh bench/linux/vulkan.sh <out>          # the worker with no loader, with no driver, and as the machine is
bench/nest.sh bench/linux/tray.sh <out>            # About from the tray; a learned rule, its notice, the click
X11=1 bench/nest.sh bench/linux/file-dialog.sh     # the parent the window names to the portal
packaging/linux/needs.sh <directory of files> 2.39 # what each executable needs; fails above the floor
bench/linux/reap.sh
```

## Linux, fifth slice: the Linux column, finished

Every Linux cell of `docs/research/rust-parity.md` that was partial, missing, or resting on
shared code alone was built or run in this slice, and the table now names the run or the
test under each. All of it ran on q, in the nested session of the third slice, with
`ulimit -c 0` and `KWIN_COMPOSE=Q` on every run. No time is quoted. No model ran on a GPU,
and no audio device was opened: a dictation is a clip (`CADENT_FAKE_MIC`), and where a
microphone had to be a device it was ALSA's null device, or no device at all, named in a
configuration given to that one process (`ALSA_CONFIG_PATH`).

Nobody was at a keyboard. The windows were worked through their accessibility actions,
and where a key had to be a key it was sent by `xdotool` to a private `Xwayland` inside the
nested session, after a check that the window with the focus was the test's own.

### What is here

| Part | How | File |
|---|---|---|
| Typing on wlroots compositors | `zwp_virtual_keyboard_v1`, as ADR 0007 has it: looked for first and typed through where the compositor offers it, with the RemoteDesktop portal beneath. Each run of text uploads a keymap of its own that holds exactly the characters it needs, so nothing depends on the user's layout | `src/platform/virtual_keyboard.rs`, `src/platform/portal_input.rs` |
| Pause and Quit in the window where there is no tray | The session's `StatusNotifierWatcher` is asked whether a host is registered, each time a window opens | `src/platform/linux.rs`, `src/resident.rs` |
| The meter gives the microphone up for a dictation | The resident process tells an open window when it starts and stops recording, and the General pane and the wizard stop listening in between | `src/link.rs`, `src/resident.rs`, `settings/src/settings.rs`, `settings/src/wizard.rs` |
| The pill fades on X11 | The Windows thread's `pill::Motion`, with the opacity given to the compositing manager as `_NET_WM_WINDOW_OPACITY` and the desktop's animation setting read from the portal | `src/platform/x11_pill.rs` |
| The pill on the focused window's monitor | The monitors as RandR lists them, and the one that holds the middle of the focused window; the whole screen where RandR lists none | `src/platform/x11_pill.rs` |
| The tray's ink follows the colour scheme while Cadent runs | ADR 0006 has the ink as a live question. The tray is told when the portal's `color-scheme` changes; on GNOME, whose bar is dark under both, it stays as it started | `src/tray/sni.rs`, `src/platform/desktop_settings.rs` |
| A parent for the file dialog on Wayland | The window's surface is exported through `xdg-foreign` on the toolkit's own connection, and the portal is given `wayland:<handle>` | `settings/src/foreign.rs`, `settings/src/main.rs` |
| A focus ring that rings | The ring drawn round the control with the focus had no size of its own, so it was a dot in the middle of the control. It takes the control's size | `settings/ui/controls.slint` |
| A window that a signal can end | A window started by the resident process inherited its blocked signals, so `kill` did nothing to it. It unblocks them as it starts | `settings/src/main.rs` |
| The session's name on the window's Linux row | "KDE Plasma", "GNOME" and so on, from `XDG_CURRENT_DESKTOP` | `src/platform/linux.rs` |
| A package is not made without `slint`'s licence texts, and takes the crate's version | `build.sh` stops if fewer than three texts are under `licenses/crates/slint-*/LICENSES/`, and names its files by `rust/Cargo.toml`'s version unless given one | `packaging/linux/build.sh`, `.github/workflows/rust.yml` |
| The runs | Thirty-one scenarios of what Cadent does around a dictation; the desktop's own settings; a stand-in wlroots compositor; the permission asked from the window; cleanup through the package's `llama-server` | `bench/linux/behave.sh`, `desktop.sh`, `wlroots.sh`, `fake_wlroots.py`, `grant.sh`, `cleanup.sh`, `alerts.py`, `monitors.py`, `tray_host.py`, `xclip.py`, `without.sh` |

### `slint`'s licence

`slint` is used under its royalty-free licence 2.0, which asks for an attribution a user
can reach. That is `AboutSlint` on the About page, and on Linux the page is reached from
the tray's "About Cadent…", which the fourth slice added (`bench/linux/tray.sh` clicks it
and reads the page: `#MadeWithSlint` is in its tree).

The three texts `slint` publishes are in every Linux package, under
`licenses/crates/slint-1.19.1/LICENSES/`: `LicenseRef-Slint-Royalty-free-2.0.md`,
`LicenseRef-Slint-Software-3.0.md` and `GPL-3.0-only.txt`. They were listed in the
directory of files, in the tarball and in the pacman package built here, and the AppImage
is that directory. `build.sh` now refuses to make a package without them.

### Shared code this slice changed

- `src/link.rs`: `ToWindow::Recording { on }`, a new message to an open window.
- `src/resident.rs`: sends it before the microphone starts and after every stop; asks the
  platform whether there is a tray host each time a window opens, where the launcher
  recipe used to hold one answer for the run; passes the platform's name for the desktop.
- `src/platform/mod.rs`: `tray_host_present()` and `desktop_name()`, each answering as
  before on Windows and macOS; `pub mod virtual_keyboard` on Linux.
- `src/main.rs`: two test drivers, `virtual-keyboard` and `tray-host`.
- `settings/src/settings.rs`, `settings/src/wizard.rs`: a `dictating` flag from that
  message, and the meter wanted only while it is off. One test,
  `the_meter_lets_go_of_the_microphone_while_a_dictation_records`.
- `settings/src/main.rs`: on Unix the window unblocks the signals it inherited; on Linux
  it names its window to the portal on Wayland as well as X11.
- `settings/ui/controls.slint`: `Ring` is given the width and height of the control it is
  in, two lines. This is markup all three systems draw, so the ring changes on all three,
  unless it was already drawn right there; only Linux was looked at.
- `Cargo.toml`: `wayland-protocols-misc` (the virtual keyboard's protocol) and `x11rb`'s
  `randr` feature. `settings/Cargo.toml`, Linux only: `wayland-client` and
  `wayland-protocols`, both already built for the toolkit. `Cargo.lock` gains three lines
  and no crate that was not in it.
- `bench/nest.sh`: `NEST_DESKTOP` names the desktop the nested session says it is.
- `.github/workflows/rust.yml`: the Linux row no longer passes a version.

`src/pill.rs`, `settings/src/announce.rs` and the vocabulary pane's reload are the Windows
thread's, used as they are.

### Typing on wlroots

No wlroots compositor is installed on q, and KWin does not offer the protocol. So
`bench/linux/fake_wlroots.py` listens as a compositor that does: it takes each keymap the
client uploads, compiles it with libxkbcommon as wlroots would, and looks every key event
up in it (`bench/linux/wlroots.sh`).

- The test driver typed `naïve café — ✓ 日本語 😀`, and the stand-in read back exactly
  that. A chord, Ctrl+Shift+V, arrived as its three keys with the modifier state a
  compositor is told.
- The resident process, with `XDG_CURRENT_DESKTOP=sway` and no paste rung, logged
  `typing through the compositor's virtual keyboard`, and a dictation of the clip arrived
  as 107 keys that spell the transcript, letter for letter.

That is what Cadent sends. What an application on Sway or Hyprland receives is on the list
for seven.

### What Cadent does around a dictation

`bench/linux/behave.sh <out> [scenario...]`, each on the X11 tier unless it says
otherwise. The notification service is a stand-in that writes down what it is sent
(`notice_server.py`).

| Scenario | What was seen |
|---|---|
| `paused` | The tray said "Cadent — paused"; the chord drew the "Paused" pill and recorded nothing |
| `limit` | With `max_utterance_seconds` at 3 the recording stopped there, and the notice read "Stopped at 3 s — transcribing what was captured." |
| `no-microphone` | With no default device the log said the microphone could not be opened and the dictation ended empty |
| `silence` | ALSA's null device: the dictation ended empty, nothing was inserted and no notice was sent |
| `bad-model` | A model file of random bytes: the notice, and "speech model failed" as the tray's title and tooltip |
| `unknown-cleanup` | A cleanup file that is not there and is not one Cadent can fetch: the notice said so |
| `modifiers` | Shift held down when the text was ready: the insertion waited its two seconds, then pasted |
| `early` | The chord while Parakeet v3 was loading: the "not ready yet" notice and no dictation |
| `unfinished` | The chord before setup is finished: the notice in today's words, no dictation, no download |
| `wizard` | Opened at a first start with no model and downloaded nothing unasked; the tray said setup was unfinished and offered "Finish setup…"; Next was held until the model was on disk; Escape during the download changed nothing; a dictation on the hotkey page showed "Transcribing"; Finish wrote `setup_complete`; skipped and closed, Cadent stayed in the tray |
| `chords` | A chord recorded in the window through the real XRecord tap was in force at once; the old chord's keys started nothing while the recorder had them; the new chord, held, dictated the clip; a minimum hold set in the window applied |
| `download` | Progress in the tray's title, 0% to 22%; "Cancel download" from the tray's menu kept the part file, 127,031,517 bytes; the next start carried on from that byte; the small model picked in the window meanwhile was the one fetched and loaded |
| `last-resort` | Wayland tier, no paste rung, typing made to fail: the transcript on the clipboard and a notice saying so |
| `restore` | A clipboard of text was put back after a paste; one holding only a picture was not |
| `history` | The history window: search, Copy raw, Copy cleaned, Delete, a new row as a dictation ended, Delete all |
| `overlay` | The move-the-pill card: nothing written until Done, then the pill drawn where it was put |
| `unreadable` | A `config.json` that is not JSON: the banner and the tray's line, the file left alone by a dictation, and kept as `config.json.broken` by "Back it up and start fresh" |
| `outside` | A value edited outside Cadent, and one that is not valid: both notes |
| `no-tray` | With no tray host the window has Pause and Quit and both work; with a stand-in host they are gone |
| `login` | "Start at login" wrote the entry, in the nest's scratch `XDG_CONFIG_HOME`; with the entry removed behind its back the box stayed ticked, which is the file's value; unticking wrote that and found nothing to remove |
| `meter` | Capture threads in the window: two on General, none on Hotkeys, none while a dictation recorded, two after |
| `not-read` | The resident process is not on the accessibility bus, and its pill is a bare X window |
| `displays` | Two monitors side by side: the pill at the bottom centre of the one the focused window was on, each way round |
| `override` | KWrite's window resolved to `org.kde.kwrite`; typed into with no rule, and left alone with a notify-only rule for that id |
| `keys` | Tab and Shift+Tab round every control of the General page; arrows changing the section; Space ticking a box, and the file having it; Enter opening the card and Escape leaving it |
| `panes` | Vocabulary: two terms added from the keyboard, one moved, removed, brought back with Undo. A snippet added. An app added by desktop id, removed, brought back. The History pane's Copy. The theme changed from the keyboard |
| `ink` | The tray's mark black under Breeze Light, white under Breeze Dark, and black again, without a restart |
| `fade` | "Paused" came in through intermediate opacities (0.01, 0.35 and 0.69 of full, then full) and was unmapped once it had gone; the narrower "Transcribing" was reached in steps (137, 134, 133, 132 pixels); recording appeared at once; with Plasma's animations off everything landed at once |
| `alerts` | Heard on the accessibility bus with no screen reader: "Setting changed — restarting the hotkey listener.", the reason a letter alone is refused, and each wizard page as it turned |
| `reload` | `vocabulary.json` rewritten from outside under the open pane: its rows changed |
| `v3` | Parakeet v3 fetched by the app's downloader, 485 MB, and the clip dictated on the processor |

The pill has no fade on Wayland because there is no pill on Wayland (ADR 0014). On X11
the opacity is a property a compositing manager draws; the run read the property and the
window's width from the X server, which has no such manager on q. Its readings are further
apart than the 180 ms the pill takes to go, so none fell inside the going; the steps of
that are the shared `pill::motion_tests`.

### The desktop's own settings

`bench/linux/desktop.sh`, with the window open as an X client.

- **GNOME's settings**, in a nested session that says it is GNOME so that the portal
  answers from its GTK backend (`NEST_DESKTOP=GNOME`; it is KWin underneath, and no GNOME
  Shell). Text scaling set to 1.5: the page title grew from 27 to 40 pixels while the
  window was open. `color-scheme` set to prefer-dark: the window went dark. High contrast
  switched on: the portal reported `contrast` 1, the window took the contrast pair, and the
  Theme row said "Your desktop is set to higher contrast, so Cadent is following your
  system colours". Animations off: read.
- **Plasma reports no contrast preference.** Four `kdeglobals` settings were tried, at
  session start and live: `[KDE] frameContrast`, `[KDE] contrast`, `[General]
  ColorScheme=BreezeHighContrast` and `[KDE] highContrast`. The portal's `contrast` stayed
  0 through all of them. Plasma's platform theme plugin takes Qt's base
  `contrastPreference`, which answers "no preference" (read in the plugin's binary), so
  on Plasma 6.8 nothing switches the contrast pair on.

### The permission, asked from the window

`bench/linux/grant.sh`, on the Wayland tier. The banner reads "Cadent needs your
desktop's permission to listen for its shortcut and to type for you. Approve the prompts
when your desktop asks.", with "Ask my desktop" beside it, and the tray's menu has the
same entry. Pressing the button had the desktop's portal put its dialog up, and there the
run ends: KDE's portal dialog cannot draw in a session composited in software (`error 7:
importing the supplied dmabufs failed`), so it could not be answered on q. Seven answered
those prompts in the second slice.

### A parent for the file dialog on Wayland

`bench/linux/file-dialog.sh`. On Wayland the window now asks the portal with
`wayland:<handle>`, the handle KWin gave for its surface through `xdg-foreign`, where it
used to ask with no parent; the request was read off the nested session's bus. The dialog
opened, the window went on answering while it was open, and the file chosen in it was in
`config.json`. On X11 it asks with `x11:<window id>`, as before. Whether the dialog then
stays over the window is the compositor's doing, and on the list for seven.

### No loader file, and cleanup through the package

- **`bench/linux/vulkan.sh`** has a fourth run. Cadent and its worker are started by
  bubblewrap in a mount namespace of their own, where `/usr/lib` is an overlay held in
  memory and `libvulkan.so*` is removed from it; the machine's files are untouched, and
  the script lists them afterwards. There the worker logged `no Vulkan loader
  (libvulkan.so.1) on this machine; only the CPU can be tried`, mapped no Vulkan or driver
  library, and dictated the clip on the processor.
- **`bench/linux/cleanup.sh`** runs cleanup through the tarball's own `llama-server`, on
  the processor, with the smallest of the four cleanup models, which the app's downloader
  fetched (0.8 GB). Twice: with the loader there and no driver named, and with no loader
  file as above. Both times the log read `cleanup: no GPU on offer; skipping it` and then
  `cleanup: ready on cpu`, `llama-server` had mapped its processor backend and no Vulkan
  library, and the dictation came out changed by it. The model is the smallest of the four
  and it shows: the clip's 107 characters came out as "And so my fellow Americans, ask what
  you can do for your country.", 65 of them, which the diff guard lets through.

### Found

- **An X server keeps Ctrl+Alt with F1 to F12 to itself.** With Ctrl and Alt held, the F
  key never reached the XRecord tap, so a recorder asked for Ctrl+Alt+F9 on X11 is given
  Ctrl+Alt and stores that. The recorder's own rule refuses the chord, with its reason,
  when it is handed one (shared test), and a chord of that kind in `config.json` gives way
  or is pointed out, as the third slice has it.
- **The focus ring was a dot.** The first capture of a control with the keyboard focus
  showed a small mark in the middle of it and no ring. The ring's element had no size, so
  its border was drawn round nothing. With the control's size it is a ring, on buttons,
  boxes, drop-downs and text fields (`settings-window/linux/x11/keys-focus-ring.png`).
- **A window's accessibility tree holds what is in view.** On the Vocabulary page the
  snippet buttons are below the fold, and they were not in the tree until the page
  scrolled. Tab from the last control in view moved the focus to "Add snippet", which
  scrolled it into view and into the tree (`behave.sh panes`). That is the toolkit's, on
  all three systems.
- **The stand-in microphone hands over its whole clip** whenever the recording stops, so
  the `limit` run shows the recording being stopped and the notice, and not three seconds
  of audio.
- **ALSA's null device has no clock.** A hold of a second and a half gave over a minute of
  silence, since it answers every read at once. Nothing was heard in it, which is what the
  run was for.
- **A window carries one label with no name**: the live region the alerts go out on, while
  it has nothing to say. It is in every settings and wizard tree since the Windows thread's
  alerts landed, so the 16 trees now hold 19 labels with no name where the third slice
  counted six: that one on each of thirteen pages, and the wizard's empty status line as
  before. A screen reader reading a window from top to bottom would meet an empty label
  there; the shared code was left as it is.
- **What q builds is for q's processor.** The engine's build asks for `-march=native`
  unless told otherwise. The CI row passes `-DGGML_NATIVE=OFF`; a package built on q by
  the commands below is for testing on q.

### Measured

Sizes are of the files `build.sh` printed. Memory is from `/proc/<pid>/smaps_rollup` three
seconds after a window opened (`bench/linux/pages.sh`, `mem.sh`), in MiB.

| | Fourth slice | Now |
|---|---|---|
| `cadent-rs` | 5.9 MiB | 6.1 MiB |
| `cadent-speech` | 50.3 MiB | 50.5 MiB |
| `cadent-settings` | 21.9 MiB | 22.0 MiB |
| The directory of files | 142.1 MiB, 615 files | 142.5 MiB, 615 files |
| `cadent-rs-0.0.0-x86_64.tar.zst` | 34.3 MiB | 34.4 MiB |
| `Cadent_Rust-0.0.0-x86_64.AppImage` | 47.4 MiB | 47.5 MiB |

| | Resident | Proportional | Anonymous | Openings |
|---|---|---|---|---|
| Settings, Wayland, accessibility off | 25.5 to 26.9 | 20.3 to 21.6 | 4.3 to 4.7 | 7 |
| Settings, Wayland, accessibility on | 26.1 to 27.5 | 20.8 to 22.2 | 4.4 to 5.1 | 14 |
| History, Wayland, off, then on | 26.1, then 26.4 to 26.8 | 20.7 to 20.8, then 21.2 to 21.4 | 4.1 to 4.3 | 3, then 6 |
| Wizard, Wayland, off, then on | 24.3 to 24.6, then 24.6 to 25.0 | 19.1 to 19.3, then 19.4 to 19.7 | 4.0 to 4.3 | 6, then 12 |
| Settings, X11, accessibility on | 27.3 to 28.8 | 20.1 to 21.6 | 4.5 to 5.1 | 7 |

The resident process of each package, read once in its smoke test with the worker loaded:
9.9 to 10.1 MiB resident, 7.0 to 7.3 proportional, 1.8 to 1.9 anonymous, over four runs.
The pacman package built from the tarball is 46.7 MiB.

All four smoke tests passed on this build (`smoke.sh`: the tarball on Wayland and on X11,
the AppImage, the unpacked pacman package), with the answers the third slice lists.

### What went wrong on q

- **My listener for announcements read the event wrongly** and printed nothing, which
  looked like the windows saying nothing. A monitor on the accessibility bus showed the
  announcements were being sent; the script was fixed.
- **The pill stayed mapped after it had faded out**, at no opacity, when I first wired the
  fade. It is unmapped when the fade ends.
- **`xrandr` is not installed on q**, so the two-monitor run defines its monitors through
  libXrandr from a script (`monitors.py`), on the private X server only, and takes them
  away again.
- **KDE's portal dialog cannot draw in the nested session**, as above. Its process ended
  with a Wayland protocol error; with `ulimit -c 0` no core file was stored.
- **The wizard's download is its default model**, Parakeet v2, 475 MB, whatever
  `config.json` names; the run fetched it, each time it ran, into a scratch folder that
  the next scenario deletes.
- No core file was stored in this slice, and the nested KWin did not use the Quadro in any
  run. The nine core files of the third slice are still in `/var/lib/systemd/coredump`.

### Commands

```sh
export CADENT_SCRATCH=<scratch>; ulimit -c 0; export KWIN_COMPOSE=Q KDE_DEBUG=1
bench/nest.sh bench/linux/behave.sh <out> [scenario...]      # what Cadent does around a dictation
NEST_DESKTOP=GNOME bench/nest.sh bench/linux/desktop.sh <out> # GNOME's settings reaching an open window
bench/nest.sh bench/linux/desktop.sh <out>                   # Plasma's
bench/nest.sh bench/linux/wlroots.sh <out>                   # typing through a stand-in wlroots compositor
QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1 bench/nest.sh bench/linux/grant.sh <out>   # the permission, asked from the window
bench/nest.sh bench/linux/cleanup.sh <directory of a package's files> <out>   # cleanup through its llama-server
bench/linux/reap.sh
```

## Linux: the list for seven

What q could not show, because it takes the laptop's GPU, a desktop somebody is logged in
to, an install, or a person. Seven worked through it on 2026-12-31: i7-6700HQ, GTX 1060 on
driver 580.196.07, Plasma 6.8.2 on Wayland, one 3840 by 2160 display at a scale of 1.9. What
is left for a person is at the end.

The packages were the ones CI built for `3d2ca98` (the `rust` run's Linux artifact): the
tarball, SHA-256 `ee7bd27a…6ca87c`, and the AppImage. The pacman package was made from that
tarball with `makepkg`. After the fixes below, a tarball built on seven from the branch went
through the same steps again.

### How the real session was handled

- Every run used a scratch `CADENT_DATA_DIR`, cache and config folder. The tarball and the
  AppImage wrote their own launcher entry and three icons to `~/.local/share`, which is the
  only place the desktop's portal looks; both were removed afterwards.
- Nothing was sent to the session unless it had been untouched for two minutes, as the
  compositor's own idle notifier tells it, and a key was pressed only while the focused
  window was the one named. `cadent live` (`src/platform/live.rs`) is the test driver that
  holds both rules; it reads KWin's window list and types through a RemoteDesktop session.
- That session was opened under the preview's own id by putting one entry in the desktop's
  permission store and taking it out again once the session was up. The two dialogs the
  desktop then raised for the preview were answered with Return by that driver. Five
  presses were sent in all, one of them the four-key hotkey, each into a window of the
  test's own or into one of those two dialogs.
- The Python app was not started, stopped or reconfigured. Its shortcuts under
  `com.mikeallisonjs.cadent` and its entry in the permission store read the same before and
  after.

### The GPU, and cleanup on it

| Seconds, median of 7, `bench/bar2.sh` | 3.5 s clip | 11.0 s | 22.0 s |
|---|---|---|---|
| Second slice, built on seven, Vulkan | 0.134 | 0.359 | 0.577 |
| **CI's tarball, Vulkan** | **0.139** | **0.359** | **0.579** |
| Second slice, processor | 0.387 | 1.118 | 2.240 |
| CI's tarball, processor | 0.408 | 1.163 | 2.325 |

- The log reads `speech: … on Vulkan1 (NVIDIA GeForce GTX 1060)`, from a worker that is no
  longer linked against the Vulkan loader and finds it when it is asked for.
- On the processor CI's build is 4 to 5% slower than one built on seven for seven's own
  processor, which is what building for any x86-64 processor costs here.
- Cleanup through the package's own `llama-server`, on the GPU (`bench/clean.sh auto`, 16
  dictations, the first dropped, median of 5): 0.479, 0.863 and 2.024 s for about 11, 30
  and 60 words, and 0.626, 1.008 and 2.170 s from release to cleaned text. The second
  slice's were 0.483, 0.872, 2.035 and 0.650, 1.032, 2.202. The model loaded in 2.9 s, and
  in 7.7 to 9.8 s the first time a server at a new path ran. Speech held 470 MiB of the
  card and cleanup 3,022 MiB.

### A real Plasma Wayland session

- **Tray.** The item registered with Plasma's own host. Its menu, read over D-Bus: the
  status line, "Clean up transcripts (AI)", "Pause dictation", "Ask my desktop" while the
  grant is owed, "Settings…", "History…", "About Cadent…", "Start at login", "Quit". "About
  Cadent…" opened the settings window.
- **The grants, under `com.mikeallisonjs.cadent-rs`.** "Ask my desktop" raised the
  desktop's two dialogs, "Global Shortcuts Requested" and "Remote Control Requested". Both
  answered: the chords bound as the desktop lists them, the input session started, and the
  tray's title lost "permission needed" at the next poll.
- **A restart on the restore token.** No dialog; the permission read as granted 58 ms
  after the portal connection. The same from the AppImage and from the installed package.
- **A dictation.** The real portal hotkey, held by the driver over a window of the test's
  own, pasted a clip's transcript into that window 0.134 s after the release and put the
  clipboard's text back.
- **The file dialog.** Opened from the Speech pane by the window's own test hook. KWin
  lists "Choose a cleanup model" as the child of "Cadent — Settings", above it and focused,
  and it went when the window did.
- **A second launch.** It raised nothing: the window stayed behind another. KWin brings a
  window forward only for an activation token, and only a launcher's click has one. Fixed:
  see below.

### The desktop-entry line and KWin's window list

The line is not what opens the list on Plasma 6.8.2. The log said `focused app from the
compositor`, and a dictation named the focused window's app id, in every case tried: the
tarball with the line in its entry; the tarball with the line taken out and the entry made
read-only, at once and again two minutes later; a copy of the tarball at a path no entry
names; the AppImage, whose executable is under `/tmp/.mount_*`; and the installed package.
The line stays in the entry, since a KWin that does ask for it would be one that predates
or postdates this one. While the screen is locked the list is empty.

### The pacman package

- `cadent-rs-preview-bin 0.0.0-1`, SHA-256 `30acdd33…352483`, from CI's tarball. It
  provides, conflicts with and replaces nothing. None of its 990 paths existed or belonged
  to another package, and `pacman -U --print` named that one file.
- Installed with `pacman -U`: `pacman -Qkk` found 990 files and none altered; `cadent-rs`
  on the path; the entry and three icons under `/usr/share`, which GIO resolves to the
  preview's name, command and icon, and `desktop-file-validate` accepts.
- Run from `/usr/bin/cadent-rs`: it wrote no entry of its own, registered with the portal
  from the system-wide one, took the window list, loaded speech on the GPU and cleanup
  through `/opt/cadent-rs/llama-server`, and opened About from the tray. A notice went to
  Plasma's own notification service under the preview's entry and icon.
- Start at login, ticked and unticked from its tray: the entry appeared in the scratch
  config folder and went again. Nothing was written to `~/.config/autostart`.
- Removed with `pacman -R`: `pacman -Q` no longer lists it and none of its files remain.
  The package built from the fixed tree (SHA-256 `d755debe…14f329`) was installed, checked
  and removed the same way.

### Notifications

Shown, in the sense that Plasma's service accepted one from the installed package, with the
preview's desktop entry, its icon and a `default` action. Nobody looked at it. The click is
by hand: a program on that session has a keyboard and no pointer.

### X11

There is no X11 session to have: `kwin_x11` and `startplasma-x11` are not installed, and a
session could not be switched in any case. What could be shown was the X11 tier on the
Wayland session's own X server, which KWin composites:

- The pill is a 32-bit override-redirect window that takes `_NET_WM_WINDOW_OPACITY`. It
  was 137 by 40 pixels on a display scaled 1.9, half the size of everything else. Fixed:
  see below.
- One display, so nothing about a second.
- A rule learned from a typing failure that was not forced, and the window's title bar and
  place in a task manager on X11, are still by hand.

### A real microphone

One dictation on the X11 tier above: 3.90 s captured, the text out 0.198 s after the
release, 0.131 s of it in the engine. Three pictures of the pill's window taken during it,
0.9 s apart, show the fourteen bars at different heights each time, between 4 and 14
pixels. The log and the data folder of that run, its history row with them, were deleted.
The settings window's General page opened a second capture stream on PipeWire while it was
up and closed it when it went. Its meter was not looked at.

### Sway or Hyprland

Neither is installed. niri 26.04 is, and offers `zwp_virtual_keyboard_v1`, so it stood in,
nested as a window. A Qt window inside it received `naïve café — ✓ 日本語 😀` typed by the
test driver, every character, and a dictation typed by the resident process, which chose
the virtual keyboard by itself (`typing through the compositor's virtual keyboard`). GNOME
is not installed.

### Settings that come across, and the cleanup floor

The two decisions of 2027-01-01 (above, under "Two decisions"), checked on seven. Every run
was on a scratch data folder with the source named by `CADENT_BRING_OVER_FROM`: a folder
made by `bench/todays_folder.py`. The installed Cadent's folder was not read, listed or
touched in any way.

- **Where today's app keeps things on Linux**, from `cadent/config.py`: one folder,
  `platformdirs.user_data_dir("Cadent", appauthor=False)`, which is `$XDG_DATA_HOME/Cadent`
  or `~/.local/share/Cadent`. Settings, vocabulary, snippets, history, models, the CUDA
  pack, portal tokens, the lock and the log are all in it; nothing of these is under
  `~/.config` but the login entry. `bring_over::todays_folder` looks in the same place, with
  one difference: a relative `XDG_DATA_HOME` is ignored, as the XDG specification says,
  where `platformdirs` uses it. A packaged preview's own folder is `…/Cadent Rust`. A plain
  build's folder is today's, and then nothing is brought (same folder).
- **Scratch XDG variables alone.** With an absolute `XDG_DATA_HOME` the source is looked for
  under it and `HOME` is never asked for
  (`an_absolute_xdg_data_home_is_where_linux_looks_and_home_is_never_read`). A run that
  moved only its settings, cache or runtime directory would find the real folder, and that
  is left so on purpose: people set one XDG variable without the others, and they are
  brought across like anyone else, from where today's app put its folder for them
  (`one_xdg_directory_set_alone_is_still_brought_from_todays_folder_and_a_test_run_never_is`).
  What keeps a test away is `CADENT_DATA_DIR`, which turns the search off, and as a second
  line any of ten test variables (`CADENT_TEST_SIGNALS`, `CADENT_FAKE_MIC`,
  `CADENT_ONLY_APP` and the like), which no person sets. Every script under `bench/linux`
  and `packaging` that starts the resident app sets `CADENT_DATA_DIR` or `--data-dir`, and
  `behave.sh`, `arrive.sh` and `floor.sh` refuse to start it with no data folder named.
- **End to end** (`nest.sh linux/arrive.sh`, and `behave.sh arrived` on the X11 tier): 29
  settings, 2 terms, 1 snippet and 3 dictations came across; no wizard opened; speech and
  cleanup loaded on the GTX 1060 and a clip was dictated; `autostart` and `paused` were
  absent from the new `config.json` and no login entry was written; a second start with
  `hotkey` changed by hand brought nothing and kept it; a start on an empty folder with no
  source opened the wizard and wrote no marker; the made-up folder's five files hashed the
  same before and after; nothing was left running.
- **Values that differ on Linux.** Today's Linux build writes chords in `keycodes.py`'s
  grammar, `stt_device` `auto`/`cuda`/`cpu`, `llm_runtime` `auto`/`cpu`, four injection
  methods and the `sendinput` alias, and desktop ids in overrides; all arrive as something
  this app runs with (`what_todays_linux_build_writes_arrives_as_something_that_works`).
  `cuda` becomes Automatic and is said. There is no ydotool or wtype choice in today's
  settings. **The microphone was the one that did not carry**: today's app names it as
  PortAudio does (`HDA Intel PCH: ALC898 Analog (hw:0,0)`, `pipewire`, `default`), this one
  as ALSA describes it (`HDA Intel PCH, ALC898 Analog`, `PipeWire Sound Server`). At the
  first start on Linux the name is now found under this app's name for it and that is said
  (`platform::linux::todays_microphone_here`; `cadent microphones` lists this app's names).
  A hardware device that is not connected keeps its place, as on a Mac and in today's app:
  its name here follows from today's alone (`Blue Yeti: USB Audio (hw:2,0)` is
  `Blue Yeti, USB Audio`), so that is what is stored, the default records meanwhile, and
  the shared "microphone not connected" notice says so once (`behave.sh away`: two
  dictations on the default device, one notice, the choice still in `config.json`).
  `default`, `sysdefault`, `pipewire` and `pulse` are whatever the system is using and
  become the default. An ALSA name that is neither (a converter plugin, a PCM of the
  person's own in `asoundrc`) has no name here that could be worked out or matched later,
  so it becomes the default and is said.
- **A microphone that will not open** (`behave.sh wontopen`, with
  `CADENT_TEST_MIC_WILL_NOT_OPEN` as the refusal): the pill said "Dictation failed", one
  notice read "The microphone could not be opened (Device or resource busy). Nothing was
  recorded.", with no Windows advice after it, no dictation was recorded, and a start
  without the stand-in dictated the clip.
- **A grant with no wizard.** Settings that arrive with setup finished skip the wizard,
  and the desktop's permission does not come with them: today's is under today's app id.
  The tray said "permission needed" and offered "Ask my desktop", and the window's banner
  had the button, but nothing told a person who only pressed the shortcut. Now a start on
  Wayland with setup finished and the permission still owed five seconds in says so once,
  in a notice that leads to Settings (`arrive.sh`: the notice, the tray entry and the
  banner, after a bring-over). X11 needs no permission and says nothing.
- **The notice.** Title 36 characters, body at most 250. The stand-in service in
  `behave.sh` received it whole, and Plasma 6.8.2's own service accepted the same words
  from the real session (an id came back; it was closed again). With more than two changes
  the body ends "And 1 more: see brought-over.json"; the whole list is in that file in the
  data folder and in the log's `first start:` line, and the About page, which the macOS
  thread added for every system, reads it out in full with a button that opens the file
  (`arrive.sh` reads the page through AT-SPI).
- **"Cleanup must keep at least"** (`nest.sh linux/floor.sh`): a spin button with that
  name and its description in the AT-SPI tree, 40 to 100. On the GTX 1060 with Qwen3 4B, a
  clip that says a sentence twice came back as one sentence: kept 0.52, set aside at the
  default 0.70, the words went in as spoken. The control was set to 40 through AT-SPI, and
  the same process's next dictation took the shorter text. The model that first showed a
  dropped clause (Llama 3.2 1B) is not in seven's scratch and was not downloaded.

### What seven showed to be wrong, and the fix

- **A second launch did not bring the window forward on a real session.** A second launch
  now sends the activation token its launcher gave it (`XDG_ACTIVATION_TOKEN`) with its
  knock, and the window spends it (`xdg_activation_v1.activate`, `settings/src/activate.rs`).
  With a token made the way a launcher's is, by a key pressed in a focused window,
  Settings came to the front of that window; from the installed package too. Started with
  no token it behaves as before: KWin marks it as wanting attention.
- **The X11 pill ignored the display's scale.** It reads `Xft.dpi` from the X server's
  resources and draws at that scale, in quarters: 274 by 80 pixels here. The label, which
  the server draws at one size, is grown to match.
- **The tray item called itself `com.mikeallisonjs.cadent`**, the Python app's id, so a
  panel's settings for one would have applied to both. It is the build's own id now.
- **The login entry was named and drawn for a prototype**: `….cadent.rs-prototype.desktop`,
  "Cadent (Rust prototype)", the Python app's icon. It is `<desktop id>.desktop` with the
  build's own name and icon; a build given no id keeps the old file name, so it can never
  overwrite today's entry.

Shared code these touched: `settings/src/main.rs` (the Linux half of `raise`, and one `mod`
line), `settings/Cargo.toml` (a comment), `src/main.rs` (two test drivers in the Linux
table), `src/platform/mod.rs` (one `mod` line). Everything else is in Linux-only files.

### What went wrong on seven

- The text-target window used for the one paste on the real session logs clipboard
  changes, so one value from the real clipboard reached the test's output. The file was
  deleted. That paste also left the clipboard with its text and without the other formats
  it had held, which is what a text-only restore does.
- The modification times of two files in the installed Cadent's folder were read with
  `stat`, to confirm they had not changed. Nothing in it was opened, listed or written.
- `pacman` ran three transactions, each with Mike's snapper hook, and left eight lines in
  `/var/log/pacman.log`.
- Plasma's notification history holds one notice from the preview and KDE's own "remote
  control" notices for its sessions.
- For the settings that come across: one notification with the arrival notice's words was
  sent to the real session's service and closed six seconds later. Nothing else ran
  outside the nested session, and nothing went wrong.

### Still by hand

- **Orca**, or any screen reader, on the three windows: the alerts spoken, a drop-down's
  chosen row read, and nothing read twice. Nothing on seven had accessibility switched on,
  and it was not switched on.
- **A click on a real notification**: the "Cadent — learned" notice, a click, and Settings
  on App overrides with the rule selected.
- **A look at the screen**: the tray's mark on the panel, a notification's name and icon,
  the pill, the level meter moving on the General page and in the wizard, and the
  preview's icon in the launcher while the package is installed.
- **A real X11 session**: the pill fading under a compositing manager, a rule learned from
  a typing failure that was not forced, the window's title bar, icon and place in the task
  manager. On a second display, the pill on the right one.
- **Sway or Hyprland**: a dictation typed into an application. niri stood in.
- **GNOME**: the Reduced tier's pages, its text size and its high contrast in a real GNOME
  Shell, GTK's file dialog.
- **The real first start**: the installed preview package started for the first time by
  Mike, with his own Cadent settings beside it. What to see: the notice, and whether
  Plasma's popup shows all of it; no wizard; the permission notice a few seconds later,
  "Ask my desktop", and a dictation afterwards; his microphone chosen by its new name on
  the General page; Start at login off; today's Cadent still running and its folder as it
  was. No test here read his folder, so his own values have not been through it.
- **A click on the permission notice** opening Settings: the notice is sent with the pane
  it leads to, as the "learned" one is, and was not clicked here.
- **A second person at the keyboard**: a key setting a chord in the desktop's shortcut
  editor, and a dictation spoken on purpose.
