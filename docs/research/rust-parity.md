# The Rust app against today's Cadent

What today's app does that a person can see, one behaviour to a row, and whether the Rust
app in `rust/` does it on each system. Written for the question "what stands between the
draft and a beta beside the Python app".

## How to read it

- **Today's app** is v0.8.0 plus what has merged to `main` since. The rows come from
  `CHANGELOG.md` on `main`, the fragments in `changelog.d/`, the ADRs, and a read of
  `cadent/` and `packaging/`. Since v0.8.0 `main` has gained two CI commits and nothing a
  person can see. The full-speed and OpenBLAS fix is in v0.8.0.
- Each cell is one of five words. **present**: it does what today's app does. **partial**:
  some of it, and the row says which. **missing**: not there. **not planned**: left out on
  purpose, and the row says why. **by hand**: built, and tested as far as a program can
  test it; what is left needs a person at a machine, and the cell says what they do. The
  Windows column has no partial and no missing cell.
- **The Windows column is from evidence**: a test in `rust/` named in the last column, or a
  run on beast described in `rust/README.md` under the slice named. "live" means real keys
  into a window the test opened (`bench/win/live2.ps1`).
- **The macOS column is from evidence since `de82a8f`**: filled in by the thread on the
  Mac, from the runs and tests described in `rust/README.md` under macOS. "shared code
  only" means the behaviour is in code every system runs, with its tests, and was not run
  on a Mac. "live" on macOS means keys posted by a test driver into a window the test
  opened; no key was pressed by hand and nothing was clicked. The column has no partial
  and no missing cell; its by-hand cells are listed in the sixth slice under macOS in
  `rust/README.md`.
- **The Linux column says where each cell comes from.** "(seven)" is a run on the laptop,
  a real Plasma session with a GTX 1060 and a microphone, as `rust/README.md` has it in its
  first two Linux sections and in "Linux: the list for seven". "(q: name)" is a run by the thread on q of the script named,
  under `rust/bench/linux/`, and `behave.sh name` is one scenario of that script; the
  README's fifth Linux slice says what each saw. Every one ran inside a headless KWin
  session the thread started, on scratch data, with the speech model on the processor and a
  clip for a microphone. Windows were worked through their accessibility actions, and where
  a key had to be a key a test driver sent it to a private X server. Nobody was at a
  keyboard there, so a "(q)" cell says what a program saw. "(shared tests)" and "shared
  code" mean what they mean in the macOS column. The column has no partial and no missing
  cell. What still takes a person is at the end of `rust/README.md`, under "Linux: the
  list for seven".
- A shared test proves the shared code. It does not prove the platform layer under it, so a
  row that leans on shared tests alone says so.

## Dictation

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Hold the chord, speak, let go, and the text is inserted | present | present | present (seven: the real XRecord hold on X11 and the portal hold on Wayland; q: `behave.sh chords`, a chord held through the XRecord tap by keys a test driver sent on a private X server, and the clip dictated) | Windows: live, slice 4 |
| The order: transcribe, write the raw row, snippet, vocabulary, cleanup, insert, record the outcome | present | present | present (shared tests) | `pipeline::tests` (10) |
| Nothing heard ends silently | present | present | present (shared tests) | `nothing_heard_inserts_nothing_and_records_nothing` |
| A recording of nothing but zeros says to check the Microphone permission | present, where today's says nothing: the pill fails and the notice says the microphone gave only silence, that it may be muted, and where Windows' switch for desktop apps is. `on_windows_silence_names_the_mute_and_the_privacy_switch`; `bench/win/mic.ps1` with a clip of zeros. Whether that switch gives silence or a refusal is not known: see "by hand" | present: `a_recording_of_nothing_but_zeros_is_a_microphone_macos_has_not_allowed`; `bench/mac/arrive.sh` with a clip of zeros: the pill fails and the notice says where the permission is | n/a | today's says it on a Mac only (`mic_permission_hint`): macOS hands an app it has not allowed silence and no error |
| 16 kHz mono capture from the chosen microphone, the default when it will not open | present: opened by its name, and the default with a notice, once, when the name matches nothing (`bench/win/mic.ps1`, the real microphone). A microphone chosen in today's Cadent comes across under this app's name for it: today's stores any of PortAudio's names, this app lists WASAPI's. One that is not connected is kept, as today's app keeps it, under the name Windows knows it by, and the default records until it returns. Only a name Windows does not know at all, or one that means "whatever Windows is using", becomes the default. `platform::win32::microphone::tests` (7); on beast a name the MME list cuts to 31 characters came across as the full name and that device was opened; a headset Windows knows and that was not connected stayed chosen, the default recorded, and one notice named it; a kernel-streaming name became the default and was said | present: opened by its name, and the default when the name matches nothing (`bench/mac/mic-chosen.sh`, the real microphone; this Mac has one input device). A microphone chosen in today's Cadent comes across under the same name, which is Core Audio's in both apps, and one that is not connected is kept, the default records, and a notice says so once (`bench/mac/mic-arrive.sh`, `microphone::tests`) | present: the real microphone, the default (seven: two dictations, the second of 3.9 s through the session's own X server, text out 0.198 s after the release). A chosen one that is not connected: the default with one notice, the choice kept (seven: `behave.sh away`) | `audio::tests`; Windows run on the fake and the real device, slice 2 |
| Recording stops at `max_utterance_seconds` and says so | present | present: shared code only; never waited out on a Mac | present (q: `behave.sh limit`, with the limit at 3 s: the recording stopped there and the notice said so) | `bench/win/edges.ps1`: with the limit set to 2 s and the chord held, the notice was logged 2,031 ms after the chord went down and what had been captured was transcribed |
| A microphone that will not open fails the dictation and says so | present since 2027-01-02: the pill fails and a notice gives the system's reason and, on Windows, where its microphone switch is. Until then the dictation ended with nothing said, on every system | present | present (q: `behave.sh no-microphone`, with ALSA given no default device for that one process: the log said the microphone could not be opened and the dictation ended empty). The shared notice (seven: `behave.sh wontopen`): the pill failed, one notice with the reason and no Windows advice, and the next start dictated) | `what_opening_ran_into_is_kept_for_the_dictation_and_cleared_by_the_next`, `a_microphone_that_would_not_open_is_said_with_the_systems_reason_and_where_to_look`, `a_microphone_that_will_not_open_does_not_hold_the_loop`. `bench/win/mic.ps1` with `CADENT_TEST_MIC_WILL_NOT_OPEN` standing in for the refusal: the notice, and no dictation. The saying is shared code (`audio::Trouble`, `resident.rs`); it has not been run on a Mac or on Linux |
| Dictating while the model loads says "not ready yet" | present | present | present (q: `behave.sh early`, the chord raised while Parakeet v3 was still loading: the notice, and no dictation) | `bench/win/edges.ps1`: the chord raised as the process started got the notice, before the model was ready |
| The chord while paused shows "Paused" and records nothing | present | present | present (q: `behave.sh paused`: the tray said paused, the pill was photographed saying "Paused", nothing was recorded) | `pill::tests::the_seven_states`; run by signal, slice 2 |
| The chord before setup is finished only says so | present | present: shared code only | present (q: `behave.sh unfinished`: the notice in today's words, no dictation and no download) | `bench/win/edges.ps1`, on an empty data folder: the notice in today's words, and no dictation. The resident process said nothing here until the sixth slice |
| A speech engine that crashes is restarted on the processor, and says so | present | present | present (seven) | slice 2: the worker was killed mid-run |
| English only, unless the multilingual model is chosen | present | present | present (shared code) | `a_model_of_one_language_is_asked_for_english_and_one_of_many_is_left_to_tell` |
| The settings meter gives the microphone up when a dictation starts | present | present: shared code only | present (q: `behave.sh meter`, on ALSA's null device: the window had two capture threads on General, none on Hotkeys, none while a dictation recorded, and two again after it) | `only_the_general_pane_listens_to_the_microphone`; slice 3 run |
| Stays resident with no window open | present | present | present (seven, sampled; q, read once per run) | every run |
| Runs at full speed where Windows would throttle a background process | present | not planned: Windows only | not planned: Windows only | `windows_is_told_to_run_this_process_at_full_speed_and_says_it_was` reads the setting back from Windows. Called by the resident process, the worker and the downloader. Not timed against a throttled run |
| numpy's thread pool is kept from reserving memory per core | not planned | not planned | not planned | there is no numpy; resident idle is 1.6 MiB private, slice 4 |

## Hotkeys

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Default chords: Ctrl+Win to dictate, Ctrl+Shift+Alt for cleanup | present | present | present (seven) | `config::tests::reads_the_keys_todays_app_writes` |
| Three modes: hold, toggle, tap-or-hold, with the minimum hold | present | present: only hold was run live | present (shared tests; hold on seven) | `chord::tests::the_table`, ported from today's cases |
| Another key during the press cancels it | present | present | present (shared tests) | `chord::tests` |
| Auto-repeat and Cadent's own keys are ignored | present | present | present (shared tests; seven on X11) | `injected_events_never_reach_the_machine` |
| Keys are never swallowed; Win does not open the Start menu | present | not planned: Windows only | not planned: Windows only | `platform/win32/input.rs` sends the mask key; live, slice 4 used Ctrl+Alt chords, so the Start menu case itself was run only in slice 1 by signal |
| The cleanup chord is a clean tap that toggles cleanup and says so | present | present | present (seven) | `a_clean_tap_fires_on_release_once_and_rearms_after_a_full_release`; live |
| Sided modifiers, letters, digits, function keys; one sided modifier alone | present | present | present on X11 (seven); on Wayland the desktop owns the chord | `keys::tests`, `recorder::tests` |
| A chord the file holds that cannot be read falls back, and Settings says so | present | present | present (shared tests). Linux only: Ctrl+Alt with F1 to F12 gives way or is pointed out (q) | `a_chord_that_cannot_be_read_leaves_the_one_in_use`; settings notices tests |
| A new chord, mode or minimum hold applies without a restart | present | present: live, `bench/mac/live-record.sh`: Ctrl+Option recorded in the settings window through the real tap, written to `config.json`, and held at once for a dictation by the same process | present on X11 (q: `behave.sh chords`: a chord recorded in the window was in force at once, with no restart, and a minimum hold set in the window applied). On Wayland the desktop owns the chord | `a_new_chord_is_listened_for_without_a_restart`; live |
| While a chord is being recorded, the keys cannot start a dictation | present | present | present on X11 (q: `behave.sh chords`: the keys of the old chord, pressed while the recorder had them, started no dictation) | `while_a_window_records_a_chord_the_keys_are_its_and_nothing_fires` |
| On Wayland the desktop owns the shortcut, and a chord with no key is stood in for | not planned: Linux only | not planned | present (seven; q for a chord Linux keeps) | README, Linux |

## Speech models

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Parakeet v2, on the GPU when it works and the processor beneath | present | present | present (seven: the first two slices, and again with the tarball CI built, whose worker finds the Vulkan loader itself: `speech: … on Vulkan1 (NVIDIA GeForce GTX 1060)`) | `models::tests::the_ladder`; measured, slices 1 and 2 |
| A small model for slow machines | present | present: not run there | present: the 110M model (seven in the bench; q fetched and ran it) | the 110M row; `the_recommended_speech_row_follows_the_cpu` |
| The four Whisper rows and the unlisted Whisper names | not planned | not planned | not planned | one engine replaces two. A config that names one gets the default row: `a_model_from_todays_list_shows_as_the_default_row` |
| Parakeet v3, the 25-language row | present | present: `bench/mac/v3.sh`: fetched on the Mac against its pinned SHA-256, loaded on Metal; a German and a French sentence word for word, an English clip as v2 | present (q: `behave.sh v3`: the app's downloader fetched the 485 MB file and the clip was dictated on the processor) | `todays_multilingual_row_is_the_multilingual_row_and_is_never_the_recommended_one`, `models::tests::the_ladder`. Run on beast: fetched by the app's downloader against its pinned SHA-256; three Spanish and two French clips transcribed correctly on Vulkan and on the processor, where v2 garbles all five; two English clips word for word as v2 |
| A model file of your own | present | present | present per the first prototype: a `stt_model` ending in `.gguf` is used as named (seven) | a `.gguf` path in `stt_model`; catalogue tests. Today's takes a Whisper name here, not a file |
| One "Recommended" row, chosen for the machine | present | present | present (q: `pages.sh`: the Speech pane's tree and the wizard's model page each name one row "Recommended"; which row a machine gets is the shared test) | `catalog::tests` |
| "Needs a graphics card" on a PC with none | not planned | not planned | not planned | both rows run on a processor |
| Runtime: automatic, or processor only | present | present: no choice is shown, as today | present: automatic (seven), processor only (q) | `the_runtimes_stay_behind_advanced`, `a_mac_has_no_speech_runtime_to_choose` |
| CUDA and DirectML as named runtimes | not planned | not planned | not planned | Vulkan and Metal are built in. A config that names one runs as automatic |
| A missing model downloads, with progress, and can be cancelled | present | present: `bench/mac/download.sh speech`: fetched on the Mac, cancelled from the tray's stand-in, carried on from the part file after a restart, checked, loaded, dictated through | present (seven: the cleanup model; q: `behave.sh download`, progress in the tray, Cancel from the tray's menu, the part kept and carried on from at the next start; `behave.sh wizard`, from the window's button) | `fetch::tests` (10); run on Windows, slices 2 to 4 |
| A stopped download starts from zero | not planned | not planned | not planned | it resumes from the part it has, and checks a SHA-256: `fetch::tests` |
| Picking another model mid-download drops the first | present | present: shared code only | present (q: `behave.sh download`: the small model picked in the window while the first was on its way) | `a_new_speech_engine_takes_over_and_the_old_one_is_released` |
| A model that will not load says so in the tray and a notice | present | by hand: allow Cadent Rust's notifications and look at one. The tray says so (slice 2 run with a bad file); the notice is the row "Notices as tray notifications" | present (q: `behave.sh bad-model`: the notice, and the tray's title and tooltip) | `ledger::tests`; slice 2 run with a bad file |
| The GPU support pack: the offer, the download, the tray entry, the wizard page, the driver note | not planned | not planned | not planned | nothing to fetch: the GPU backend ships in the worker |
| Starts on a PC with no graphics driver | by hand: a PC with no graphics driver | not planned: Metal is the system's | present (q: `vulkan.sh`): the worker asks for the Vulkan loader late. With no loader file at all, in a mount namespace of the process's own, with the loader counted as missing by a test switch, and with the loader there and no driver named, the GPU rung failed and the clip was dictated on the processor | the worker does not need `vulkan-1.dll` to start (import table, also printed by CI for the build it packages) and falls to the processor when every Vulkan call fails (`CADENT_TEST_NO_VULKAN`). `llama-server.exe` and the libraries it needs to start do not import Vulkan either; `ggml-vulkan.dll` does, and is loaded by llama.cpp at run time. What Windows' own loader and llama.cpp do where the file is absent needs such a PC. Today's app does start there |

## Cleanup

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Off by default; switched from the tray, Settings or the chord | present | present | present (seven) | live; `cleanup_is_switched_from_here_too` |
| The four models, with "Recommended", "Not enough memory", "May be slow" | present | present | present (q: `pages.sh`: the pane's tree names the four with their labels as q's 31 GiB and no GPU give them; which label a machine gets is the shared test) | `catalog::tests` |
| A file of your own, chosen in a dialog | present | present: the dialog was not opened | present (q: `file-dialog.sh`): the desktop's own dialog through the portal, answered, and told which window it is over on X11 and on Wayland. On seven's real Plasma session KWin lists the dialog as the settings window's child, above it | `choose_a_file_asks_for_one_and_a_cancel_changes_nothing`; the dialog opened live, nothing chosen in it |
| Loaded when switched on, unloaded when off or paused | present | present | present (seven) | measured: 0 MiB after, slices 2 and 4 |
| A missing model downloads; an unknown file says it cannot be downloaded | present | present: `bench/mac/download.sh cleanup` (cancel, restart, carry on, load on Metal, one cleaned dictation) and `download.sh unknown` | present (seven; q: `behave.sh unknown-cleanup` for the second half) | `a_missing_model_or_server_is_an_error_that_names_it` |
| GPU first, then the processor, each proved by generating | present | present | present (seven: also through the package's own `llama-server`, from the tarball and from `/opt/cadent-rs` once installed) | `cleanup_server::tests`; measured |
| Never holds a dictation up: any failure inserts the uncleaned text | present | present | present (shared tests) | `with_no_model_resident_cleanup_hands_back_the_raw_text`, `an_exchange_returns_the_answer_or_gives_up_at_the_deadline` |
| Today's time limit, token cap and diff guard | present | present | present (shared tests) | `cleanup::tests::it_agrees_with_todays_app`, which runs the guard with its floor at today's 0.4 |
| A cleanup may keep as few as four words in ten of what was heard | not planned: it must keep 70% of what was said, fillers and repeats aside, and the figure is a setting. Mike, 2027-01-01: "let's raise the floor, but allow a setting for it" | not planned: as Windows. Run on Metal (`bench/mac/guard.sh`): a cleanup that kept 0.55 was set aside at the 0.70 floor; after the settings window set 40% the next dictation in the same run took the shorter text | not planned: as Windows (seven: `linux/floor.sh` on the GTX 1060 with Qwen3 4B: a cleanup that kept 0.52 was set aside at 0.70 and the words went in as spoken; the control, a named spin button in the AT-SPI tree, was set to 40 through AT-SPI and the same process took the shorter text next) | `a_dropped_clause_is_refused_by_default_and_accepted_at_todays_floor`, `taking_out_fillers_and_stutters_costs_nothing_against_the_floor`, `the_floor_never_refuses_at_0_4_what_todays_rule_accepts`, `how_much_a_cleanup_must_keep_is_a_percentage_written_as_a_share`. `bench/win/guard.ps1` on beast: the shortened sentence was refused and the words went in as spoken; the settings window set 40% and the next dictation in the same run took the shorter text. See "A cleanup that drops a clause" |
| The transcript is data, not instructions; thinking is stripped | present | present | present (shared tests) | `the_model_is_sent_the_hardened_prompt_and_a_bounded_budget` |
| Snippets are never cleaned | present | present | present (shared tests) | `a_snippet_is_inserted_verbatim_and_skips_correction_and_cleanup` |
| Same words as today's cleanup | not planned: a different build of llama.cpp runs the same model file, so the words are not promised to match | present | present on the GPU: 15 of 15 (seven). Not planned on the processor, as on Windows, where a different build of llama.cpp runs the same model file: 8 of 15 (seven) | what is promised is today's prompt, limits and guard: `cleanup::tests::it_agrees_with_todays_app`. Windows figures in slice 2 |

## Vocabulary and snippets

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| `vocabulary.json`, read for every dictation, seeded with an example | present | present | present (shared tests) | `vocabulary::tests`, `the_files_are_reread_for_every_dictation_and_a_broken_one_never_blocks` |
| Terms hint the engine, in file order | present | present (shared code) | present (shared code) | `the_engine_is_hinted_with_the_terms_and_never_their_aliases`. The engine biases its Parakeet decoder towards the terms (`transcribe-phrase-boost` in the pinned crate), which today's Parakeet cannot do at all. The effect on a clip was not measured |
| Correction: exact, sounds-like, case, then fuzzy with Metaphone | present | present | present (shared tests) | `vocabulary::tests::it_agrees_with_todays_app`, on a corpus today's code answered |
| A broken file switches the feature off for that dictation and says so | present | present | present (shared tests) | `loading_is_tolerant` |
| `snippets.json`: a whole utterance that equals a trigger | present | present | present (shared tests) | `snippets::tests` |

## Insertion

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Type, paste, paste without restore, notify only | present | present | present (seven). On a compositor that offers `zwp_virtual_keyboard_v1`, typing goes through it, as ADR 0007 has it (q: `wlroots.sh`, against a stand-in compositor that decodes each key with libxkbcommon; seven: inside a nested niri 26.04, which offers the protocol, a Qt window received every character typed, an emoji among them, and a dictation was typed into it. Sway and Hyprland are not installed there) | `inject::tests`; live |
| Type by default on Windows and X11; paste on macOS and Wayland | present | present | present (seven) | `config::tests`; README |
| Waits up to 2 s for the modifiers to come up | present | present | present (q: `behave.sh modifiers`: with Shift held down by a test driver the insertion waited its two seconds and then pasted) | `inject.rs`; live with real chords |
| Typing that fails falls through to paste | present | not planned, as today | present on X11 (q: typing made to fail, and the paste landed in a text box the test opened) | `x11_falls_through_to_paste_when_typing_fails`; live with the failure forced |
| Paste: clipboard saved, marked to stay out of clipboard history, restored only if nobody else wrote it | present | present | present (seven) | `a_copy_by_someone_else_is_not_overwritten`; live |
| Only plain text is put back | present | present | present (q: `behave.sh restore`: a clipboard of text was put back after the paste; one holding only a picture was not) | as today |
| When all fails the transcript is left on the clipboard, and it says so | present | present | present (q: `behave.sh last-resort`, on the Wayland tier with no paste rung and typing made to fail: the transcript was on the clipboard and the notice said so) | `every_insertion_outcome_is_recorded_and_reported` |
| An elevated window is left alone, and it says why | present | present: Accessibility and secure input | not planned: Windows only | `a_window_that_would_drop_the_input_is_left_alone`; never run against a real elevated window |
| Per-app overrides with every field | present | present | present on X11 and Plasma (seven: on a real Plasma 6.8.2 session KWin gave the window list to the tarball, to the AppImage and to the installed package, with the `X-KDE-Wayland-Interfaces` line in the desktop entry and with it taken out, so the line is not what opens it there). On X11 the app is its desktop id (q: `behave.sh override`: KWrite's window class resolved to `org.kde.kwrite`; with no rule the text was typed into it, and with a notify-only rule for that id it was not) | `overrides` pane tests (16); live |
| Windows' nine shipped rules | present | not planned | not planned | `windows_ships_its_measured_rules` |
| A rule learned when typing fails, with a notice | present | not planned, as today | present on X11, as ADR 0007 has it (q: `tray.sh`, with the failure forced: the rule was written and the notice sent). Not planned on Wayland | `an_app_is_learned_once_and_never_over_a_rule_that_names_it`; live with the failure forced, never against an app that really swallows keys |
| Typing in chunks | present | present | present (shared tests) | `typing_is_chunked_by_utf16_unit_and_never_through_a_surrogate_pair` |

## History

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| The same `history.db`, the raw row written before insertion | present | present | present (shared tests; seven) | `the_raw_transcript_is_in_history_before_it_is_inserted`; today's code reads the file |
| `history_enabled` off; retention pruned at start and on change | present | present | present (shared tests; seven for off) | `history::tests`, `a_shorter_retention_is_written_and_applied_now` |
| The history window: search, table, copy raw, copy cleaned, delete, delete all with a question | present | present: opened | present (q: `pages.sh`, opened on Wayland and X11, captured, its tree read; `behave.sh history`: search, Copy raw, Copy cleaned, Delete, a new row after a dictation, Delete all) | `history_view::tests` (7); opened and read through UI Automation, slice 3; copy live |
| The detail view with both texts | present | present | present (q: `pages.sh`, captured and its tree read; `behave.sh history` copied each text from it) | `opening_a_dictation_shows_both_texts_in_full_each_with_a_copy` |

## The pill

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Always on top, click-through, never takes the focus | present | present | present on X11 (seven: the second slice, and on the session's own X server, which KWin composites: a 32-bit override-redirect window) | slice 2 captures; `overlay::tests` |
| Seven states, the cleanup glyph, the failure labels | present | present | present on X11 (seven). It is drawn at the scale `Xft.dpi` names: 274 by 80 pixels on the laptop's display at 182 dpi, where it was half that before seven's third run | `pill::tests`, `overlay::tests` |
| At least 400 ms on screen | present | present | present (shared tests) | `a_hide_waits_out_the_floor_measured_from_the_first_show` |
| The meter: logarithmic, grey after two silent seconds | present | present | present on X11 (seven) | `a_voice_attacks_at_once_decays_slowly_and_goes_grey_after_two_silent_seconds` |
| Bottom centre of the focused window's screen | present | present | present on X11 (q: `behave.sh displays`, two monitors side by side as RandR lists them on a private X server: the pill was at the bottom centre of the one the focused window was on, each way round; `the_pill_goes_to_the_monitor_the_focused_window_is_on`) | `the_pill_goes_above_the_taskbar_of_its_own_display_or_where_it_was_put`. Beast has one display, so a second was never seen |
| Hidden by the setting, except failures | present | present | present (shared tests) | `the_toggle_hides_activity_and_never_a_failure` |
| Move it, with snap, Reset and Done | present | present: never dragged | present on X11, which has the only pill (q: `behave.sh overlay`: the card opened, nothing was written until Done, and the pill then drew where it was put; `behave.sh keys`: Escape left the card and wrote nothing). Snap and Reset are the shared tests | `moving_the_overlay_shows_the_real_pill_and_writes_only_on_done`. Dragged through UI Automation, not by a mouse |
| Fades, and none when the system has animations off | present | present: `cadent pill-fade` reads the panel: full after 134 ms, gone after 196 ms, a new width after 167 ms, recording at the first reading; all at the first reading with Reduce Motion stood in. Switching Reduce Motion on is by hand | present on X11 (q: `behave.sh fade`, the window's opacity and width read from the X server: "Paused" came in through intermediate opacities and was unmapped once gone, a new width was reached in steps, recording appeared at once, and with Plasma's animations off everything landed at once) | `pill::motion_tests` (5): 100 ms in, 180 ms out, 150 ms to a new width, recording at once, everything at once with animations off. `bench/win/fade.ps1`, three runs reading one pixel of the pill: it came in through an intermediate brightness over 47 to 62 ms after the first visible step, and went through three over 140 to 157 ms. Frames are 33 ms apart. "Show animations in Windows" was not switched off |
| No pill on Wayland; failures become notifications | not planned | not planned | present (seven) | README, Linux |

## Tray and notices

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| The menu in today's order, with ticks | present | present: never clicked | present (seven: clicked on the real panel; q: read over D-Bus, with "About Cadent…" under "History…") | `the_menu_keeps_todays_order_and_ticks_what_is_on`. It adds "About Cadent…" and "Start with Windows" |
| The status line and the tooltip | present | present | present (seven) | `ledger::tests` |
| Three marks by shape; paused before attention | present | present | present (shared tests) | `the_mark_follows_paused_then_faults` |
| Download progress in the tray | present | present: shared code only | present (q: `behave.sh download`: the tray's title counted up from 0% until Cancel) | `ledger::tests`; seen in slice 2 |
| A click on the icon toggles pause | present | not planned, as today | not planned, as today | `shell.rs`; never clicked by a mouse |
| The ink follows the taskbar and a contrast theme | present | present: a template | present (q: `behave.sh ink`: black under Plasma's light scheme, white under its dark one, and changed while running when the scheme was). A contrast setting has nothing to add: the ink is black or white already | `the_ink_follows_the_taskbar_and_a_contrast_theme_overrides_it`; a contrast theme was never switched on |
| Notices as tray notifications | by hand: an installed copy, and a look at the screen | by hand: allow Cadent Rust's notifications and look at one. From the bundle each notice goes to Notification Center and a click opens the pane it leads to (`platform/darwin/notices.rs`, `notices::tests`); a bare executable keeps them in the log | present (seven: from the installed package Plasma's own service took the notice, under the preview's desktop entry and icon; nobody looked at the screen. q: received by a stand-in service) | sent, and Windows accepts the call. On beast no tray balloon shows for any program. The installer gives the app an identity of its own for notifications; that needs an install to see |
| A click on a notice opens Settings where it points | by hand: a click on a real notification | not planned: no notice | present (q: against a stand-in notification service, the click opened App overrides on the learned rule). On seven Plasma's service took a notice carrying its `default` action; the click on it is by hand, since a program there has no pointer | the vocabulary and learned-rule notices lead to their panes: `toast_leading_to`, and live with the click raised as the event the tray raises |
| Pause survives a restart | present | present | present (shared tests) | `store::tests` |

## The settings window

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Six panes in three groups, every change at once | present | present | present (q: `pages.sh`, opened on Wayland and X11, captured, its tree read; `behave.sh panes` and `keys`: each change made in the window was in the file at once) | `todays_six_panes_in_three_groups_and_about_after_them`. A seventh, About, is new |
| Opening it again raises the one that is open | present | present | present (q: `smoke.sh`, in each package: a second launch raised it and opened no other). On seven's real Plasma session KWin brings a window forward only for an activation token: a second launch now hands on the one its launcher gave it, and Settings came to the front of another window; started with none, KWin marks it as wanting attention and leaves it where it is | `asking_for_an_open_window_raises_it_and_starts_nothing` |
| The banner for a `config.json` that cannot be read, with its two ways out | present | present: shared code only | present (q: `behave.sh unreadable`: the banner and the tray's line; a dictation left the file as it was; "Back it up and start fresh" kept it as `config.json.broken`) | `a_config_that_cannot_be_read_gets_a_banner_and_a_way_out` |
| The notices for a value edited outside, and for one that is not valid | present | present: shared code only | present (q: `behave.sh outside`, both notes; `checks.sh`, the note for a chord a desktop cannot use) | settings notices tests (3) |
| The permission banner | not planned: no grant on Windows | present | present (q: `grant.sh`, on the Wayland tier: the banner and the tray's entry, and "Ask my desktop" pressed, at which the desktop's portal put its dialog up; seven: on the real Plasma session under `com.mikeallisonjs.cadent-rs`, both of the desktop's dialogs came up and were answered, both chords were bound, the input session started, and a restart used the saved token with no dialog; the Python app's shortcuts under `com.mikeallisonjs.cadent` read the same before and after) | `the_permission_banner_uses_the_platforms_words_and_goes_when_granted` |
| Pause and Quit in the window where there is no tray | present | n/a: the menu bar is always there | present (q: `behave.sh no-tray`: with no tray host in the session the window has Pause and Quit, and both do it; with a stand-in host they are not there) | `pause_and_quit_are_in_the_window_only_where_there_is_no_tray` |
| The restart hints | present | present | present: in the captures and the trees (q) | pane tests named `the_page_reads_as_todays_does` |
| General: the wizard, run at login, microphone, meter, theme, the overlay card | present | present | present (q: `pages.sh`; `behave.sh login`, `meter`, `overlay`, `keys` and `panes`: start at login, the meter, the overlay card, the boxes from the keyboard, the theme) | `general` tests (8); captures and UI Automation trees in `docs/research/settings-window/` |
| Hotkeys: both recorders with their problems, mode, sides, minimum hold | present | present: the pane's 15 tests, and a chord recorded end to end live (`bench/mac/live-record.sh`) | present (q: `pages.sh`; `behave.sh chords`: a chord recorded and the minimum hold set; `behave.sh alerts`: a letter alone refused, with its reason). Ctrl+Alt with F1 to F12 is refused by the recorder's rule, which is Linux only; an X server does not deliver the F key with Ctrl+Alt held, so on X11 the recorder is given the two modifiers and no more | `hotkeys` tests (15); recorded end to end live |
| Speech and cleanup: both pickers, download and cancel, advanced runtimes | present | present | present (q: `pages.sh`; `behave.sh download`: another model picked in the window; `behave.sh wizard`: the download from a window's button). The download itself is the resident process's, as on the other two | `speech` tests (12) |
| Vocabulary: table, filter, add, move, remove with undo, sort for reading, the two warnings | present | present | present (q: `pages.sh`; `behave.sh panes`: two terms added from the keyboard, one moved down, removed, and brought back with Undo) | `vocab` tests (14) |
| Snippets: list, editor, add, remove with undo | present | present | present (q: `pages.sh`; `behave.sh panes`: the Add button, below the fold, reached with Tab, and a snippet added with Enter and in `snippets.json` at once) | `a_snippet_is_added_named_edited_and_removed_with_an_undo`. A trigger can be renamed here; today's cannot |
| A file edited elsewhere reloads the pane as it changes | present | present: `bench/mac/elsewhere.sh`: a term another program wrote was in the window's own picture two seconds later | present (q: `behave.sh reload`: `vocabulary.json` rewritten from outside under the open pane, and its rows changed) | `a_file_edited_elsewhere_is_shown_at_the_next_look_and_the_selection_follows_it`; the window looks once a second. On beast an edit by another program was in the window's UI Automation tree 1,039 ms later |
| "N terms past the hint budget", after a dictation dropped some | not planned: this engine has no budget; every term is used | not planned: as Windows | not planned: as Windows | today's note is about Whisper's 223-token prompt. This engine takes the terms as a list of phrases to favour, with no limit in its source |
| App overrides: table, detail, add with suggestions, remove with undo, restore the built-in rules | present | present | present (q: `pages.sh`; `behave.sh panes`: an app added by its desktop id, removed, and brought back with Undo; `tray.sh`: the learned rule selected). The suggestions are installed apps by desktop id | `overrides` tests (16) |
| History pane: retention and the 25 newest with Copy | present | present | present (q: `pages.sh`; `behave.sh panes`: a dictation just made was listed, and Copy put it on the clipboard) | `recent` tests (5) |

## The wizard

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Shown at first start when setup is unfinished and no model is on disk | present | present | present (q: `behave.sh wizard`: opened at a first start with no model, and nothing downloaded unasked) | slice 3 run on an empty data folder |
| Welcome, basics, model, hotkey, summary, with Back, Skip and Next | present | present | present (q: `pages.sh`, each page on Wayland and X11, captured, its tree read; `behave.sh wizard`: Next, Skip and Finish pressed) | `wizard::tests` (18) |
| The permission page where a grant is missing | not planned: no grant | present | present (q: `pages.sh`: opened by telling the window the grant is missing, and captured) | `the_pages_come_in_todays_order_and_permission_joins_only_where_a_grant_is_missing` |
| The GPU pack page | not planned | not planned | not planned | no pack |
| Next waits for a model; Escape is ignored during a download | present | present: download not run | present (q: `behave.sh wizard`: Next was held until the model was on disk, and Escape sent while it downloaded changed nothing) | `next_waits_for_a_model_and_skip_is_beside_it` |
| The hotkey page works before setup is finished and mirrors the pill | present | present: shared code only | present (q: `behave.sh wizard`: a dictation made on that page before Finish, and the page said "Transcribing") | `the_hotkey_page_names_the_chord_and_mirrors_the_pill` |
| Leaving it unfinished keeps Cadent in the tray with "Finish setup…" | present | present: the menu entry is tested; not run | present (q: `behave.sh wizard`: skipped and closed, Cadent stayed, with "Finish setup…" in the tray's menu) | `escape_or_the_close_button_leaves_setup_unfinished` |
| "Change hotkey…" does nothing; the microphone and login choices wait for a restart | not planned | not planned | not planned | both are faults in today's app. Here the choices are written and applied as they are made: `the_basics_are_written_as_they_are_chosen` |

## Starting, the files, and one copy at a time

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| One Cadent at a time | present | present | present (seven) | `the_second_claim_on_a_name_is_refused`; run |
| A second launch leaves | present | present | present, and asks the first for its settings window over a socket (q; seven, from the installed package) | it also asks the first for its settings window, which today's does only on Linux with no tray |
| A log in the data folder | present | present | present (seven; q) | `cadent-rs.log`; transcripts are left out unless asked for |
| `config.json` as today's writes it: per-key, atomic, unknown keys and hand edits kept | present | present | present (shared tests) | `store::tests` (5); `bench/todays_folder.py` makes one with today's code and the Rust app reads it |
| An unreadable file is never written | present | present | present (shared tests) | `a_file_that_cannot_be_read_is_never_written` |
| A wrong value falls back for the run and is never rewritten | present | present | present (shared tests) | `a_wrong_typed_value_falls_back_to_its_default` |
| The data folder | not planned for the preview: a folder of its own, so it cannot touch today's. At its first start it brings settings, words and history across from today's, once and without asking (Mike, 2027-01-01) | not planned for the preview: as Windows. The bundle names `Cadent Rust` in its `Info.plist` (`the_packaged_mac_app_keeps_its_files_apart_from_todays`); today's is `~/Library/Application Support/Cadent`, from `platformdirs` in today's `config.py`. The first start brings settings across (`bench/mac/arrive.sh`, in scratch, from a made-up folder). Mike's own first start is by hand | present: `$XDG_DATA_HOME/Cadent`, and `Cadent Rust` in the preview's packages (q). Brought across at the first start (seven: `linux/arrive.sh`, `behave.sh arrived`): settings, words and history from a made-up folder, no wizard, nothing at a second start, the wizard with no source, the folder's hashes unchanged, no login entry. On Linux a microphone named as PortAudio names it is found under this app's name, one that is not connected is kept under the name it will have, somebody with one XDG directory set alone is brought across like anyone else, and a Wayland start with setup finished and no grant says so in a notice that leads to Settings | the same place and files when built plain. The preview package is compiled to use a folder of its own, `Cadent Rust`. See "Bringing settings over" `bring_over::tests` (15), `bench/win/arrive.ps1` |
| Run at login | present | by hand: tick Start at login in the bundle, log out and in. The agent is written, linted and removed in a scratch directory (`bench/mac/behave3.sh`) | present (seven: from the installed package, `com.mikeallisonjs.cadent-rs.desktop` with the preview's name and icon, written to a scratch folder, read back, removed; q: `behave.sh login`, from the window's box). In an AppImage it names the AppImage's own file (shared test) | `autostart::tests`, on a scratch key. Under the prototype's own name, so it is not today's entry. Never run by a real login on beast |
| The setting shows the file's value, not the system's | present | present: shared code only | present (q: `behave.sh login`: with the entry removed behind the window's back the box stayed ticked, as `config.json` has it) | as today |

## Installing

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| A per-user installer with no UAC, a Start menu shortcut, a login task, a "Launch" box | by hand: run the installer | n/a | n/a | `packaging/windows/cadent-rust.iss` compiles to an installer locally and in CI's `package` job. It has never been run, on any machine |
| Upgrade and uninstall stop the running app; uninstall asks about the data | by hand: run the installer | n/a | n/a | written in the script after today's; never run |
| A signed installer | by hand: Mike's certificate | by hand: Mike's Developer ID and notarisation. The bundle is signed ad hoc and verifies (`build_app.sh`) | n/a | no certificate was used. Mike's |
| The Store listing | not planned for a beta | n/a | n/a | the listing is the Python app's |
| A disk image for Apple silicon | n/a | present: built, attached read-only, and the app run from inside it: speech and cleanup loaded, one cleaned dictation, nothing installed (`bench/mac/dmg.sh`). Signing is the row above | n/a | README, macOS |
| AppImage, tarball and the AUR recipe | n/a | n/a | present: all three built and run in place under a preview's names (q: `smoke.sh`, four runs); the tarball and the AppImage are also built by CI on `ubuntu-24.04`, and both ran on seven's real Plasma session. The pacman package, made there from CI's tarball, was installed with `pacman -U`, run from `/usr/bin/cadent-rs`, and removed with `pacman -R`, which left none of its 990 files. Publishing them is the release workflow's, which this PR does not touch | no Linux package is described |
| A version number | by hand: a release sets the number | by hand: a release sets the number. The bundle, the disk image's name and the About page take `rust/Cargo.toml`'s (`build_app.sh`) | by hand: a release sets the number. The packages' file names and the About page take `rust/Cargo.toml`'s (`build.sh`) | one number, in `rust/Cargo.toml`: the About page shows it and the Windows package takes it. It says 0.0.0 until a release sets it |
| The licence of every part, in the package | present | present | present: `notices.py` for the Linux target, 317 crates, none without a text (q), and a package is not made without `slint`'s three licence texts (`build.sh`) | `packaging/notices.py`: 221 crates on Windows and 234 on macOS, none without a text |
| Built by CI | present | present | present: `rust.yml`'s `package` job has a Linux row, unsigned, an artifact of the run | `rust.yml`'s `package` job, a Windows row and a macOS row. Unsigned (macOS: ad hoc), an artifact of the run |

## Looks and access

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Follow the system, or light, or dark, as it changes | present | present | present (q: `looks.sh`, Plasma's colour scheme changed under an open window; `desktop.sh`, GNOME's `color-scheme` likewise) | `theme::tests`; captures in both |
| A contrast theme takes over with the system's colours, and the Theme row says why | by hand: switch a contrast theme on | by hand: switch Increase Contrast on and open the settings window. The colours are read from the system (`sys::mac`); the forced look is captured | present (q: `desktop.sh`, GNOME's high contrast switched on under an open window, which the portal's GTK backend reports: the window took the contrast pair and the Theme row said why). Plasma 6.8 reports no contrast preference whatever its settings, so there nothing switches it on | `a_contrast_theme_overrides_the_setting_with_the_systems_own_colours`, with the colours forced. No contrast theme has been switched on |
| The Windows text-size setting | by hand: change the text-size setting | not planned: Windows only | present (q: `desktop.sh`: GNOME's text scaling set to 1.5 under an open window, and its title grew from 27 to 40 pixels) | read and applied: `the_text_size_and_the_animation_setting_come_from_the_system`. Seen only with the scale forced |
| Every control reachable and usable from the keyboard, with a focus ring | present | present | present (q: `behave.sh keys`, keys sent to the window on a private X server: Tab and Shift+Tab went round every control of the page, the arrows changed the section, Space ticked a box and the file had it, Enter pressed a button, Escape left the card; the ring is in `x11/keys-focus-ring.png`) | `keyboard.rs` (13 checks, no screen); Tab order live on the Hotkeys page |
| Every control named for a screen reader | by hand: listen with a screen reader | by hand: listen with VoiceOver. Every control has a name and a role in the AX trees (`docs/research/settings-window/mac/ax/`) | present (q: `pages.sh`): 16 AT-SPI trees, every control named and focusable; a drop-down's chosen row is an element inside it | every control has a name and a role in the UI Automation tree (`docs/research/settings-window/uia/`). No screen reader has read it |
| Spoken alerts: a wizard page, a setting that restarts something, a download, an undo, a chord that cannot be recorded | present | present: `bench/mac/alerts.py` heard macOS's announcement notification from the window: "Step 2 of 5 — Microphone & basics" after Next, "Removed “Kubernetes”." after Remove. VoiceOver was not started; hearing it speak is by hand, in the row "Every control named" | present (q: `behave.sh alerts`, listening on the accessibility bus with no screen reader running: "Setting changed — restarting the hotkey listener.", the reason a letter alone is refused, and each wizard page as it turned, all polite) | `announce::tests` (5), `an_undo_on_offer_and_an_app_that_has_a_rule_are_said_aloud`, `a_page_is_announced_as_it_turns_and_the_test_dictation_as_it_goes`, `a_screen_reader_is_told_the_start_the_stop_and_the_end_and_never_the_running_total`. `bench/win/alerts.ps1` listened for UI Automation's LiveRegionChanged event on the window: "Step 2 of 5 — Microphone & basics" after Next, "Removed “Kubernetes”." after Remove. No screen reader was run |
| The pill is not read out | present | present: its panel offers a screen reader nothing; not checked with one | present (q: `behave.sh not-read`: the resident process is not on the accessibility bus at all, and its pill is a bare X window) | it is a bare window with no accessible tree |

## What is left on Windows

Nothing that code can finish. Each of these is built and waits for a person; the list is
also at the top of `rust/README.md`.

- **Run the installer** on a PC or a VM, upgrade over it, uninstall it with and without
  the data. That covers both installer rows, the login task and the Start menu shortcut.
- **Look for a notification** from the installed copy, and click one. On beast no tray
  balloon shows for any program, so nothing can be seen there.
- **Start it on a PC with no graphics driver.**
- **Switch on a contrast theme**, change the **text-size setting**, and **listen with a
  screen reader**.
- **Sign the installer**, and **set a version** with a release.

Never met for real, though each is tested with the condition forced: an app that swallows
typed keys, an elevated window, a second display.

## A cleanup that drops a clause

Found by the Linux thread and reproduced on beast. It was not a difference between the two
guards: they were the same rule and gave the same answer. It is a case today's rule lets
through. On 2027-01-01 Mike decided: "let's raise the floor, but allow a setting for it".
What was found comes first; what was done about it is under "The floor, and the setting".

**The clip.** `jfk.wav`, 11 seconds. Both apps hear:

> And so, my fellow Americans, ask not what your country can do for you, ask what you can
> do for your country.

**With the smallest cleanup model** (Llama 3.2 1B, Q4_K_M, 808 MB), on the processor:

| | What cleanup generated | What was inserted |
|---|---|---|
| The Rust app, through llama.cpp's `llama-server` b13842 | "And so, my fellow Americans, ask what you can do for your country." (66 characters; a clause gone) | the shorter text, four runs of four |
| Today's app's `Cleaner`, on `llama-cpp-python` 0.3.38 | the sentence unchanged, three runs of three | the sentence unchanged |

On q the same run gave 65 characters, without the first comma.

**What each guard says to the shorter text.** Today's `diff_guard_ok`, called on the two
strings: accepted. No new word; the word sequences are 0.743 alike, where the rule
rejects below 0.5; 13 words are left of 22, a ratio of 0.591, where the rule rejects
below 0.4. The Rust guard is that rule ported, and is held to it on 301 pairs that
today's code answered, this one now among them
(`cleanup::tests::it_agrees_with_todays_app`). So today's app would insert the shorter
text too, if its model wrote it.

**Why only one of them wrote it.** Not the prompt and not the sampling. The system
prompt, the transcript tags, the token limit and temperature 0 are the same, and the two
runtimes build the same prompt text from the model's own template apart from the
begin-of-text marker, which `llama-server` adds when it tokenises. Fed today's prompt as
plain text, `llama-server` still wrote the shorter sentence. What differs is the build
of llama.cpp underneath, which is the difference the table's "Same words as today's
cleanup" row already names. One sentence and one model show that it can happen; they do
not show how often, or that today's runtime never does it on another sentence.

**What a stricter rule would have to be**, for whoever decides: this output keeps every
word it uses and loses nine in the middle, so only a floor on how much may be deleted
catches it, and today's floor is 40% of the words kept. Fillers and false starts are
deleted on purpose, which is why the floor is low.

To repeat it: `rust/bench/win/guard.ps1` for the Rust app, and
`python rust/bench/today_guard.py <model>` for today's code, in an environment with the
`cleanup` extra; neither starts today's app.

### The floor, and the setting

This is for the Rust app. Today's Python app is not changed, so this is now a deliberate
difference between the two.

**What the floor is measured against.** Today's floor is on the plain count: words
written over words heard, at least 0.4. Raising that number does not work. A cleanup that
only takes out fillers and stutters can leave barely half the words ("okay so like the the
meeting is at three" becomes "The meeting is at three.", 5 of 9), which is lower than the
dropped clause kept (13 of 22). So the floor here is on what was said: the words written
over the words heard once the five filler words the guard already knows and a word said
twice running are left out. Taking those out costs a cleanup nothing, and everything else
it leaves out counts against it. Every other part of the guard is today's.

**The evidence.** Four cleanup models (Llama 3.2 1B and 3B, Qwen3 1.7B and 4B), each on
the processor and on the GPU on beast, cleaned 25 transcripts: the 15 spoken ones of
`rust/bench/win/texts.txt`, full of fillers, and 10 fluent sentences where anything
missing is a loss. That gave 95 distinct outputs of 200. Each was read and judged: **kept**
(nothing said is missing), **trimmed** (a hedge or a courtesy such as "I think" or
"please" is gone, the meaning is not), **lost** (something said is missing, or the
sentence no longer says it), or **added** (the model wrote a remark of its own). The
judgements are one reader's, the Windows thread's, and are in
`rust/bench/guard-pairs.json` beside each pair. To those were added the ten pairs of the
parity fixture that today's guard accepts. Today's guard, imported from today's code,
accepts 103 of the 105: 77 kept, 9 trimmed, 15 lost, 2 added. The table is how many of
each kind a floor would refuse (`uv run --frozen python rust/bench/guard_floor.py`):

| Floor | Plain count: kept | trimmed | lost | What was said: kept | trimmed | lost |
|---|---|---|---|---|---|---|
| 0.40 | 0 | 0 | 0 | 0 | 0 | 0 |
| 0.50 | 0 | 0 | 1 | 0 | 0 | 1 |
| 0.55 | 0 | 3 | 3 | 0 | 0 | 1 |
| 0.60 | 1 | 4 | 7 | 0 | 0 | 3 |
| 0.65 | 2 | 4 | 8 | 0 | 0 | 6 |
| 0.70 | 6 | 4 | 9 | 0 | 0 | 6 |
| 0.75 | 8 | 5 | 10 | 0 | 0 | 6 |
| 0.80 | 10 | 6 | 13 | 2 | 3 | 9 |
| 0.85 | 35 | 8 | 15 | 4 | 4 | 11 |
| 0.90 | 40 | 8 | 15 | 4 | 6 | 11 |

No floor on the plain count separates the two groups: at 0.60, the first value that
refuses the dropped clause, it also refuses one cleanup that kept everything and four
that only trimmed. On what was said, a floor anywhere from 0.65 to 0.75 refuses six that
lost something and none that did not: the dropped clause in both the forms it took, "Send the
contract to Dana, not to the whole team" losing both its "not"s on two models, a voice
note cut to a third, and a truncated sentence from the fixture. **The default is 0.70**,
the middle of that range.

**What it does not catch.** Nine of the fifteen lossy cleanups keep more than 70% and
are still accepted: a dropped "and tell nobody else" (0.80), an instruction to draft a
reply that the model carried out instead of writing down (0.78 and 0.84), and sentences
where two words went missing from the middle ("we could the release to next week",
0.96 and 1.00). Raising the floor to 0.80 would refuse three more of them and five
cleanups that were fine. A count of words cannot see a sentence that lost its verb.

**The setting.** `cleanup_min_kept` in `config.json`, a share from 0.4 to 1.0. On the
settings window's Speech & cleanup page it is "Cleanup must keep at least", a percentage
from 40 to 100, with the line: "How much of what you said a cleanup has to keep, not
counting filler words and repeats. Higher: a cleanup that drops more is thrown away and
your words go in as spoken. Lower: cleanup may trim more." It is read without a restart.
A missing value is the default; one outside the range is the default and is reported on
that page like any other value the file holds that cannot be used.

**At 0.4 it is today's rule.** What was said is never more than what was heard, so the
share of it kept is never less than the plain share, and today's rule already demands 0.4
of that. The parity fixture is still run at 0.4 and still gives today's answer on all 301 of its pairs.

**When a cleanup is refused** nothing changes from today: the words go in as spoken, no
notice is shown, and History has the text with nothing in its cleaned column. The log
gains a line saying the guard set the answer aside and what share it kept.

## Bringing settings over from today's Cadent

The preview package keeps its own data folder (`%LOCALAPPDATA%\Cadent Rust`), so a tester
starts with nothing: no settings, vocabulary, snippets, history, learned rules or models.
The two apps write the same files in the same formats. `config.json`, `vocabulary.json`,
`snippets.json` and `history.db` are read by either. The cleanup models are the same
files. The speech models are not: today's are Whisper and ONNX folders, and this engine
loads one GGUF file.

Three ways across.

**1. Copy on request.** A person asks, and the files are copied from the old folder into
the new one. The old folder is only read.

- While both are installed: nothing is shared, so neither app can damage the other's
  data. The two drift apart from the moment of the copy: a word added in one is not in
  the other. A cleanup model is on disk twice (2.5 GB for the default).
- It can be run again. History is added to, not replaced.
- It commits to nothing. The folder can still be shared or taken over later.

**2. Share the folder.** Build the preview to use `%LOCALAPPDATA%\Cadent`.

- Nothing to bring over, and no drift.
- While both are installed, and worse while both run: each app reads `config.json` at
  start and writes single keys back, so a change in one is not seen by the other until it
  restarts, and each shows the other's edits as "edited outside Cadent". Each registers
  its own login entry from the same `autostart` key. Each records its own history rows
  into the same file, which SQLite allows; the Rust app has put the file in write-ahead
  mode, which today's app reads. `stt_model` means a Whisper name to one and may mean a
  file to the other; the Rust app falls back to its default row for a name it does not
  know, and today's app would try to download a name it does not know.
- The Rust app would write new keys and values into the file the released app depends
  on. A fault in a preview could cost a person their real settings. Uninstalling either
  app offers to delete the folder both use.

**3. Take the folder over when the Python app is retired.** The Rust app becomes Cadent,
with Cadent's folder, installer identity and login entry.

- Right in the end, and wrong for a beta beside the Python app: it is route 2 until the
  day the Python app is gone.

**Recommended then: copy on request now, and take the folder over at retirement.** A beta's
job is to be tried without risk to the app a person relies on, and route 1 is the only
one where the preview cannot touch that app's data. The cost is drift, which a tester can
close by asking again, and a second copy of a cleanup model. At retirement the Rust app
is built with the `Cadent` folder name and needs no import at all, because the formats
are the same. The decision is Mike's.

### What was decided

Mike, 2027-01-01: "I think we should migrate the existing settings every time without
user input". That is route 1 made automatic. It is read here as: for every user, with no
prompt and no command to run, once, at the first start of this app on a machine where
today's Cadent has been used, and not again on later starts. If he meant something else
by "every time", such as bringing changes across at every start, this is the sentence to
correct.

### What happens at the first start

Before the app reads or writes anything else in its own data folder, it looks at it. If
there is no `config.json` there and no `brought-over.json`, and today's Cadent folder
holds settings, words or history, it brings them across (`bring_over::first_start`).

| What | At the first start | Why |
|---|---|---|
| `config.json`, every key not named below | brought as it is, unknown keys and comments included | the two apps read the same file |
| `app_overrides`, learned ones among them | brought | they are in `config.json` |
| `setup_complete` | brought as it is | somebody who finished setup is not walked through it again. The speech model this engine needs is fetched at start when it is missing, with its own notice, and a grant the new program lacks is still asked for by the tray and the settings banner |
| `autostart` | not brought; start at login stays off | today's Cadent still has its own login entry, and a second would start both. The notice says so |
| `paused` | not brought | it is where the old app happened to be left, not a choice |
| `stt_model` that is a Whisper name | becomes `parakeet-tdt-0.6b-v2`; Parakeet v3 stays v3; a `.gguf` stays | this engine has no Whisper. Listed in the notice |
| `stt_engine` | becomes `parakeet` | the only engine |
| `stt_device`, `llm_runtime` naming CUDA or DirectML | becomes `auto` | Vulkan and Metal are built in. Listed in the notice |
| `hotkey`, `cleanup_hotkey` this app cannot parse | left out, so the usual chord is used | listed in the notice |
| `llm_model_path` inside today's folder | pointed at the same place in this app's folder | so that this app never writes a download into today's folder |
| `vocabulary.json`, `snippets.json` | copied | |
| `history.db` | copied as a snapshot | read-only, by SQLite's own copy |
| the cleanup models | not brought | gigabytes, at a start. If cleanup is on the model downloads again, and the notice says so. `cadent-speech bring-over --only models --apply` copies them |
| the speech models | not brought | today's are in formats this engine does not read |
| `cadent.log`, `cuda/`, the lock file, portal tokens | not brought | they belong to the other program |

**Copy only.** Today's folder is opened for reading. Nothing in it is written, moved,
renamed or deleted, and a test compares every byte of it before and after.

**Once.** `brought-over.json` is written in this app's folder when the first start has
looked, with what came, what was changed and when. While it is there nothing is brought
again, so a setting changed or reset afterwards stays as the person left it. A folder
that already has a `config.json` is never touched either, which covers everyone who ran
the preview before this.

**All or nothing.** The files are written to a folder of their own first and moved into
place at the end, `config.json` last. A start cut short before that leaves no settings,
so the next start begins again. If this app's folder cannot be written, whatever was
moved is taken out again, the marker records why, and the notice says nothing was
brought and nothing was changed.

**What cannot be read** in today's folder, a `config.json` that is not JSON or a damaged
`history.db`, is left, said in the notice, and the rest still comes.

**What the person sees.** One notification, once: "Cadent — your settings came with
you", and for example "Brought from Cadent: 29 settings, 2 terms, 1 snippet, 3
dictations. Start at login is off here while Cadent still starts at login. Speech model
'distil-small.en' became Parakeet v2." Windows shows 255 characters of a notification, so
the text stops at 250 and ends "And N more: see brought-over.json" when there is more to
say; the whole list is in that file and in the log. Then, if the speech model is not on
disk, the usual notice that it is downloading.

**Where today's folder is**, one function, `bring_over::todays_folder`, which is what
`platformdirs` answers for today's app: `%LOCALAPPDATA%\Cadent` on Windows,
`~/Library/Application Support/Cadent` on macOS, `$XDG_DATA_HOME/Cadent` or
`~/.local/share/Cadent` on Linux. It takes the system and the environment as arguments,
so all three are tested on any one.

**A run on a data folder of its own never looks there.** When `CADENT_DATA_DIR` is set,
which is what `--data-dir` does and what every bench and live script on all three systems
does, the app does not look for today's folder and does not read the variables that
locate it (`a_run_on_a_data_folder_of_its_own_never_looks_for_todays_real_folder`).
`CADENT_BRING_OVER_FROM` names a folder for such a run to bring from, for tests. Every
script under `rust/bench` that starts the app was checked before this was run: each sets
`CADENT_DATA_DIR` or passes `--data-dir`, and none needed changing.

**Run on Windows, in scratch** (`rust/bench/win/arrive.ps1`), against a folder made by
today's storage code: 29 settings, 2 terms, 1 snippet and 3 dictations came across; the
app started with no wizard, loaded the speech model, loaded the cleanup model from the
rewritten path and dictated; a second start brought nothing and left a hotkey changed by
hand in between as it was; a start on an empty scratch folder with no folder named
brought nothing and opened the wizard; today's folder hashed the same before and after.
Not run: the real `%LOCALAPPDATA%\Cadent`, which is for Mike's own first start of an
installed copy.

### The command, for a folder given by hand



`cadent-speech bring-over --from FOLDER`, in `rust/src/bring_over.rs`, is kept. It is
for bringing again later, into a folder that already has settings, or from a folder that
is somewhere else. It has no default folder to read, so the folder must be named.

- Without `--apply` it lists what the folder holds and changes nothing.
- With `--apply` it brings `config.json` (every key but `autostart`, `paused` and
  `setup_complete`, laid over what is there, with a cleanup model path that pointed into
  the old folder pointed at the same place in the new one), `vocabulary.json` and
  `snippets.json` (the old file replaces the new), `history.db` (rows added, none twice)
  and the cleanup models (copied, unless that name and size is there).
- Every file it replaces is first copied beside itself as `<name>.before-bring-over-<time>`.
- `autostart` is not brought because a `true` would make the preview register itself at
  login, which nobody asked for. `setup_complete` is not brought because the wizard is
  what fetches this engine's speech model.
- The old folder is opened for reading only. One caution: if the old `history.db` is in
  write-ahead mode, which only the Rust app sets, SQLite may create its `-shm` file
  beside it while reading. A folder written by today's app is not in that mode.

Tested two ways, neither near `%LOCALAPPDATA%\Cadent`:

- Six tests in `bring_over::tests` on folders made in the temporary directory, one of
  which compares every byte of the old folder before and after.
- A folder made in scratch by today's own storage code, without starting today's app:
  `rust/bench/todays_folder.py` calls `ConfigStore`, `jsonstore` and `History`. Listed:
  31 settings with 11 app overrides, 2 terms, 1 snippet, 3 dictations, 1 cleanup model.
  Applied: 28 settings brought and three kept, both files replaced, 3 dictations added
  with their modes and outcomes, the model copied, the model path rewritten. Applied
  again: 0 dictations added, 0 models copied. The old folder's files hashed the same
  before and after.

Not done, on purpose: a button in the settings window, bringing the speech models, and
merging vocabulary or snippets term by term.
