# Cadent's resident process in Rust: a Linux prototype

The first prototype named in `docs/research/native-host-language.md` §8. It does the whole
dictation loop on Linux with no settings UI, reading today's `config.json`. It is not shipped,
not packaged and not built in CI. The Python app is untouched.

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
