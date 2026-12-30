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
