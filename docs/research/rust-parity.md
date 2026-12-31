# The Rust app against today's Cadent

What today's app does that a person can see, one behaviour to a row, and whether the Rust
app in `rust/` does it on each system. Written for the question "what stands between the
draft and a beta beside the Python app".

## How to read it

- **Today's app** is v0.8.0 plus what has merged to `main` since. The rows come from
  `CHANGELOG.md` on `main`, the fragments in `changelog.d/`, the ADRs, and a read of
  `cadent/` and `packaging/`. Since v0.8.0 `main` has gained two CI commits and nothing a
  person can see. The full-speed and OpenBLAS fix is in v0.8.0.
- Each cell is one of four words. **present**: it does what today's app does. **partial**:
  some of it, and the row says which. **missing**: not there. **not planned**: left out on
  purpose, and the row says why.
- **The Windows column is from evidence**: a test in `rust/` named in the last column, or a
  run on beast described in `rust/README.md` under the slice named. "live" means real keys
  into a window the test opened (`bench/win/live2.ps1`).
- **The macOS column is from evidence since `de82a8f`**: filled in by the thread on the
  Mac, from the runs and tests described in `rust/README.md` under macOS. "shared code
  only" means the behaviour is in code every system runs, with its tests, and was not run
  on a Mac. "live" on macOS means keys posted by a test driver into a window the test
  opened; no key was pressed by hand and nothing was clicked.
- **The Linux column says where each cell comes from.** "(seven)" is a run on the laptop,
  a real Plasma session with a GTX 1060 and a microphone, as `rust/README.md` has it in its
  first two Linux sections; nothing there has been repeated since the code under it changed.
  "(q)" is the thread on q: the windows, the packages and the checks of the third and fourth
  Linux slices, inside a headless KWin session it started itself, on scratch data. Nobody
  was at a keyboard there, no key or click was sent by hand, and q is not a desktop anyone
  is logged in to, so a "(q)" cell says what was seen and not that a person could use it.
  "(shared tests)" and "shared code only" mean what they mean in the macOS column. GNOME, a
  real X11 session and wlroots compositors have not been run by either.
- A shared test proves the shared code. It does not prove the platform layer under it, so a
  row that leans on shared tests alone says so.

## Dictation

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Hold the chord, speak, let go, and the text is inserted | present | present | present (seven: the real XRecord hold on X11 and the portal hold on Wayland; q: by its stand-in signal, from a clip) | Windows: live, slice 4 |
| The order: transcribe, write the raw row, snippet, vocabulary, cleanup, insert, record the outcome | present | present | present (shared tests) | `pipeline::tests` (10) |
| Nothing heard ends silently | present | present | present (shared tests) | `nothing_heard_inserts_nothing_and_records_nothing` |
| 16 kHz mono capture from the chosen microphone, the default when it will not open | present | partial: only the default was opened | present: the real microphone, the default (seven) | `audio::tests`; Windows run on the fake and the real device, slice 2 |
| Recording stops at `max_utterance_seconds` and says so | present | present: shared code only; never waited out on a Mac | shared code only: not run on Linux | code in `resident.rs`; no test, and never waited out in a run |
| A microphone that will not open fails the dictation and says so | present | present | shared code only: not run on Linux | `a_microphone_that_will_not_open_does_not_hold_the_loop` |
| Dictating while the model loads says "not ready yet" | present | present | present (q: seen once, when a script signalled too early) | code in `resident.rs`; seen in slice 2's first-run logs |
| The chord while paused shows "Paused" and records nothing | present | present | shared code only: not run on Linux | `pill::tests::the_seven_states`; run by signal, slice 2 |
| The chord before setup is finished only says so | present | present: shared code only | shared code only: not run on Linux | code in `resident.rs`; wizard tests cover the hotkey page exception |
| A speech engine that crashes is restarted on the processor, and says so | present | present | present (seven) | slice 2: the worker was killed mid-run |
| English only | present | present | present (shared code) | `speech/runtime.rs` asks for `en` |
| The settings meter gives the microphone up when a dictation starts | present | present: shared code only | shared code only: every window on q ran with no microphone | `only_the_general_pane_listens_to_the_microphone`; slice 3 run |
| Stays resident with no window open | present | present | present (seven, sampled; q, read once per run) | every run |
| Runs at full speed where Windows would throttle a background process | present | not planned: Windows only | not planned: Windows only | `platform::keep_full_speed` is called by the resident process, the worker and the downloader. The effect was not measured against a throttled run |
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
| A new chord, mode or minimum hold applies without a restart | present | partial: never recorded end to end | shared code only: not run on Linux | `a_new_chord_is_listened_for_without_a_restart`; live |
| While a chord is being recorded, the keys cannot start a dictation | present | present | shared code only: no chord was recorded on Linux | `while_a_window_records_a_chord_the_keys_are_its_and_nothing_fires` |
| On Wayland the desktop owns the shortcut, and a chord with no key is stood in for | not planned: Linux only | not planned | present (seven; q for a chord Linux keeps) | README, Linux |

## Speech models

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Parakeet v2, on the GPU when it works and the processor beneath | present | present | present (seven) | `models::tests::the_ladder`; measured, slices 1 and 2 |
| A small model for slow machines | present | present: not run there | present: the 110M model (seven in the bench; q fetched and ran it) | the 110M row; `the_recommended_speech_row_follows_the_cpu` |
| The four Whisper rows and the unlisted Whisper names | not planned | not planned | not planned | one engine replaces two. A config that names one gets the default row: `a_model_from_todays_list_shows_as_the_default_row` |
| Parakeet v3, the 25-language row | missing | missing | missing | the engine is asked for English, and no v3 file is in the catalogue. See the gaps |
| A model file of your own | present | present | present per the first prototype: a `stt_model` ending in `.gguf` is used as named (seven) | a `.gguf` path in `stt_model`; catalogue tests. Today's takes a Whisper name here, not a file |
| One "Recommended" row, chosen for the machine | present | present | shared code only; the pane and the wizard page were captured on q | `catalog::tests` |
| "Needs a graphics card" on a PC with none | not planned | not planned | not planned | both rows run on a processor |
| Runtime: automatic, or processor only | present | present: no choice is shown, as today | present: automatic (seven), processor only (q) | `the_runtimes_stay_behind_advanced`, `a_mac_has_no_speech_runtime_to_choose` |
| CUDA and DirectML as named runtimes | not planned | not planned | not planned | Vulkan and Metal are built in. A config that names one runs as automatic |
| A missing model downloads, with progress, and can be cancelled | present | partial: not run on a Mac | present: the cleanup model (seven) and the 110M model (q) were fetched by it; cancel was not run on Linux | `fetch::tests` (10); run on Windows, slices 2 to 4 |
| A stopped download starts from zero | not planned | not planned | not planned | it resumes from the part it has, and checks a SHA-256: `fetch::tests` |
| Picking another model mid-download drops the first | present | present: shared code only | shared code only: not run on Linux | `a_new_speech_engine_takes_over_and_the_old_one_is_released` |
| A model that will not load says so in the tray and a notice | present | partial: the tray says so; the notice goes to the log | shared code only: not run on Linux | `ledger::tests`; slice 2 run with a bad file |
| The GPU support pack: the offer, the download, the tray entry, the wizard page, the driver note | not planned | not planned | not planned | nothing to fetch: the GPU backend ships in the worker |
| Starts on a PC with no graphics driver | partial | not planned: Metal is the system's | present by its own switch: the worker asks for the Vulkan loader late; with the loader counted as missing, and with the loader there and no driver named, the GPU rung failed and the CPU ran (q). A machine that really has no loader is for seven | the worker no longer needs `vulkan-1.dll` to start (import table), and falls to the processor when every Vulkan call fails (test switch). Not shown on a PC that lacks the file. Today's app does start there |

## Cleanup

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Off by default; switched from the tray, Settings or the chord | present | present | present (seven) | live; `cleanup_is_switched_from_here_too` |
| The four models, with "Recommended", "Not enough memory", "May be slow" | present | present | shared code only; the pane was captured on q | `catalog::tests` |
| A file of your own, chosen in a dialog | present | present: the dialog was not opened | present: the desktop's own dialog through the portal, answered in a nested session | `choose_a_file_asks_for_one_and_a_cancel_changes_nothing`; the dialog opened live, nothing chosen in it |
| Loaded when switched on, unloaded when off or paused | present | present | present (seven) | measured: 0 MiB after, slices 2 and 4 |
| A missing model downloads; an unknown file says it cannot be downloaded | present | partial: not run on a Mac | present (seven; the second half shared code only) | `a_missing_model_or_server_is_an_error_that_names_it` |
| GPU first, then the processor, each proved by generating | present | present | present (seven) | `cleanup_server::tests`; measured |
| Never holds a dictation up: any failure inserts the uncleaned text | present | present | present (shared tests) | `with_no_model_resident_cleanup_hands_back_the_raw_text`, `an_exchange_returns_the_answer_or_gives_up_at_the_deadline` |
| Today's time limit, token cap and diff guard | present | present | present (shared tests) | `cleanup::tests::it_agrees_with_todays_app` |
| The transcript is data, not instructions; thinking is stripped | present | present | present (shared tests) | `the_model_is_sent_the_hardened_prompt_and_a_bounded_budget` |
| Snippets are never cleaned | present | present | present (shared tests) | `a_snippet_is_inserted_verbatim_and_skips_correction_and_cleanup` |
| Same words as today's cleanup | partial | present | partial: 15 of 15 on the GPU, 8 of 15 on the processor (seven) | a different runtime build; Windows figures in slice 2 |

## Vocabulary and snippets

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| `vocabulary.json`, read for every dictation, seeded with an example | present | present | present (shared tests) | `vocabulary::tests`, `the_files_are_reread_for_every_dictation_and_a_broken_one_never_blocks` |
| Terms hint the engine, in file order | partial | partial | partial (shared code) | handed to the engine with the audio: `the_engine_is_hinted_with_the_terms_and_never_their_aliases`. Whether Parakeet uses it is the engine's; today's Parakeet takes none either |
| Correction: exact, sounds-like, case, then fuzzy with Metaphone | present | present | present (shared tests) | `vocabulary::tests::it_agrees_with_todays_app`, on a corpus today's code answered |
| A broken file switches the feature off for that dictation and says so | present | present | present (shared tests) | `loading_is_tolerant` |
| `snippets.json`: a whole utterance that equals a trigger | present | present | present (shared tests) | `snippets::tests` |

## Insertion

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Type, paste, paste without restore, notify only | present | present | present (seven) | `inject::tests`; live |
| Type by default on Windows and X11; paste on macOS and Wayland | present | present | present (seven) | `config::tests`; README |
| Waits up to 2 s for the modifiers to come up | present | present | shared code only: not run on Linux | `inject.rs`; live with real chords |
| Typing that fails falls through to paste | present | not planned, as today | present on X11 (q: typing made to fail, and the paste landed in a text box the test opened) | `x11_falls_through_to_paste_when_typing_fails`; live with the failure forced |
| Paste: clipboard saved, marked to stay out of clipboard history, restored only if nobody else wrote it | present | present | present (seven) | `a_copy_by_someone_else_is_not_overwritten`; live |
| Only plain text is put back | present | present | shared code only: not run on Linux | as today |
| When all fails the transcript is left on the clipboard, and it says so | present | present | shared code only: not run on Linux | `every_insertion_outcome_is_recorded_and_reported` |
| An elevated window is left alone, and it says why | present | present: Accessibility and secure input | not planned: Windows only | `a_window_that_would_drop_the_input_is_left_alone`; never run against a real elevated window |
| Per-app overrides with every field | present | present | present on X11 and Plasma (seven). On X11 the app is now its desktop id where a desktop file answers for its window class, which no run has shown against a real app | `overrides` pane tests (16); live |
| Windows' nine shipped rules | present | not planned | not planned | `windows_ships_its_measured_rules` |
| A rule learned when typing fails, with a notice | present | not planned, as today | present on X11, as ADR 0007 has it (q: with the failure forced; the rule was written and the notice sent). Not planned on Wayland | `an_app_is_learned_once_and_never_over_a_rule_that_names_it`; live with the failure forced, never against an app that really swallows keys |
| Typing in chunks | present | present | present (shared tests) | `typing_is_chunked_by_utf16_unit_and_never_through_a_surrogate_pair` |

## History

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| The same `history.db`, the raw row written before insertion | present | present | present (shared tests; seven) | `the_raw_transcript_is_in_history_before_it_is_inserted`; today's code reads the file |
| `history_enabled` off; retention pruned at start and on change | present | present | present (shared tests; seven for off) | `history::tests`, `a_shorter_retention_is_written_and_applied_now` |
| The history window: search, table, copy raw, copy cleaned, delete, delete all with a question | present | present: opened | present: opened on Wayland and X11 in a nested session on q, captured, its tree read; nothing clicked; what its buttons do is shared code only | `history_view::tests` (7); opened and read through UI Automation, slice 3; copy live |
| The detail view with both texts | present | present | present: opened on Wayland and X11 in a nested session on q, captured, its tree read; nothing clicked | `opening_a_dictation_shows_both_texts_in_full_each_with_a_copy` |

## The pill

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Always on top, click-through, never takes the focus | present | present | present on X11 (seven) | slice 2 captures; `overlay::tests` |
| Seven states, the cleanup glyph, the failure labels | present | present | present on X11 (seven) | `pill::tests`, `overlay::tests` |
| At least 400 ms on screen | present | present | present (shared tests) | `a_hide_waits_out_the_floor_measured_from_the_first_show` |
| The meter: logarithmic, grey after two silent seconds | present | present | present on X11 (seven) | `a_voice_attacks_at_once_decays_slowly_and_goes_grey_after_two_silent_seconds` |
| Bottom centre of the focused window's screen | present | present | not stated: one display only | `the_pill_goes_above_the_taskbar_of_its_own_display_or_where_it_was_put`. Beast has one display, so a second was never seen |
| Hidden by the setting, except failures | present | present | present (shared tests) | `the_toggle_hides_activity_and_never_a_failure` |
| Move it, with snap, Reset and Done | present | present: never dragged | shared code only: X11 has the only pill, and the card was not opened on Linux | `moving_the_overlay_shows_the_real_pill_and_writes_only_on_done`. Dragged through UI Automation, not by a mouse |
| Fades, and none when the system has animations off | partial | partial: the windows read Reduce Motion; the pill comes and goes at once | not looked at on Linux | the setting is read; the pill appears and goes without a fade at all |
| No pill on Wayland; failures become notifications | not planned | not planned | present (seven) | README, Linux |

## Tray and notices

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| The menu in today's order, with ticks | present | present: never clicked | present (seven: clicked on the real panel; q: read over D-Bus, with "About Cadent…" under "History…") | `the_menu_keeps_todays_order_and_ticks_what_is_on`. It adds "About Cadent…" and "Start with Windows" |
| The status line and the tooltip | present | present | present (seven) | `ledger::tests` |
| Three marks by shape; paused before attention | present | present | present (shared tests) | `the_mark_follows_paused_then_faults` |
| Download progress in the tray | present | present: shared code only | shared code only: not looked at on Linux | `ledger::tests`; seen in slice 2 |
| A click on the icon toggles pause | present | not planned, as today | not planned, as today | `shell.rs`; never clicked by a mouse |
| The ink follows the taskbar and a contrast theme | present | present: a template | present: the ink follows the desktop's colour scheme at start; a contrast setting was never switched on | `the_ink_follows_the_taskbar_and_a_contrast_theme_overrides_it`; a contrast theme was never switched on |
| Notices as tray notifications | partial | missing: they go to the log; a failure is on the pill | present (seven: seen as calls on a bus with no service; q: received by a stand-in service) | sent, and Windows accepts them. None has been seen on screen on beast, where a plain script's balloon does not show either. See the gaps |
| A click on a notice opens Settings where it points | partial | not planned: no notice | present (q: against a stand-in notification service, the click opened App overrides on the learned rule). A real desktop's service is for seven | the vocabulary and learned-rule notices lead to their panes: `toast_leading_to`; the click was raised as an event, never made |
| Pause survives a restart | present | present | present (shared tests) | `store::tests` |

## The settings window

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Six panes in three groups, every change at once | present | present | present: opened on Wayland and X11 in a nested session on q, captured, its tree read; nothing clicked | `todays_six_panes_in_three_groups_and_about_after_them`. A seventh, About, is new |
| Opening it again raises the one that is open | present | present | present: a second launch raised it and opened no other; whether a compositor brings it to the front was not seen | `asking_for_an_open_window_raises_it_and_starts_nothing` |
| The banner for a `config.json` that cannot be read, with its two ways out | present | present: shared code only | shared code only: not opened on Linux | `a_config_that_cannot_be_read_gets_a_banner_and_a_way_out` |
| The notices for a value edited outside, and for one that is not valid | present | present: shared code only | shared code only; the note for a chord a desktop cannot use was seen (q) | settings notices tests (3) |
| The permission banner | not planned: no grant on Windows | present | present: in a linked window on the Wayland tier, with "Ask my desktop"; the button was not pressed | `the_permission_banner_uses_the_platforms_words_and_goes_when_granted` |
| Pause and Quit in the window where there is no tray | present | n/a: the menu bar is always there | missing on Linux: a tray host is assumed to be there | `pause_and_quit_are_in_the_window_only_where_there_is_no_tray` |
| The restart hints | present | present | present: in the captures and the trees (q) | pane tests named `the_page_reads_as_todays_does` |
| General: the wizard, run at login, microphone, meter, theme, the overlay card | present | present | present: opened on Wayland and X11 in a nested session on q, captured, its tree read; nothing clicked; the meter ran with no microphone | `general` tests (8); captures and UI Automation trees in `docs/research/settings-window/` |
| Hotkeys: both recorders with their problems, mode, sides, minimum hold | present | partial | present: opened on Wayland and X11 in a nested session on q, captured, its tree read; nothing clicked; no chord was recorded. Ctrl+Alt with F1 to F12 is refused, which is Linux only | `hotkeys` tests (15); recorded end to end live |
| Speech and cleanup: both pickers, download and cancel, advanced runtimes | present | present | present: opened on Wayland and X11 in a nested session on q, captured, its tree read; nothing clicked; the download ran from the resident process, not from the window | `speech` tests (12) |
| Vocabulary: table, filter, add, move, remove with undo, sort for reading, the two warnings | present | present | present: opened on Wayland and X11 in a nested session on q, captured, its tree read; nothing clicked | `vocab` tests (14) |
| Snippets: list, editor, add, remove with undo | present | present | present: opened on Wayland and X11 in a nested session on q, captured, its tree read; nothing clicked | `a_snippet_is_added_named_edited_and_removed_with_an_undo`. A trigger can be renamed here; today's cannot |
| A file edited elsewhere reloads the pane as it changes | missing | missing | missing | the pane reads the file when it is shown. See the gaps |
| "N terms past the hint budget", after a dictation dropped some | missing | missing | missing | nothing counts the engine's budget. See the gaps |
| App overrides: table, detail, add with suggestions, remove with undo, restore the built-in rules | present | present | present: opened on Wayland and X11 in a nested session on q, captured, its tree read; nothing clicked; the suggestions are installed apps by desktop id | `overrides` tests (16) |
| History pane: retention and the 25 newest with Copy | present | present | present: opened on Wayland and X11 in a nested session on q, captured, its tree read; nothing clicked | `recent` tests (5) |

## The wizard

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Shown at first start when setup is unfinished and no model is on disk | present | present | shared code only: not run on Linux | slice 3 run on an empty data folder |
| Welcome, basics, model, hotkey, summary, with Back, Skip and Next | present | present | present: each page opened on Wayland and X11 in a nested session on q, captured, its tree read; nothing clicked | `wizard::tests` (18) |
| The permission page where a grant is missing | not planned: no grant | present | present: opened by telling the window the grant is missing; captured | `the_pages_come_in_todays_order_and_permission_joins_only_where_a_grant_is_missing` |
| The GPU pack page | not planned | not planned | not planned | no pack |
| Next waits for a model; Escape is ignored during a download | present | present: download not run | shared code only: not run on Linux | `next_waits_for_a_model_and_skip_is_beside_it` |
| The hotkey page works before setup is finished and mirrors the pill | present | present: shared code only | shared code only: not run on Linux | `the_hotkey_page_names_the_chord_and_mirrors_the_pill` |
| Leaving it unfinished keeps Cadent in the tray with "Finish setup…" | present | present: the menu entry is tested; not run | shared code only: not run on Linux | `escape_or_the_close_button_leaves_setup_unfinished` |
| "Change hotkey…" does nothing; the microphone and login choices wait for a restart | not planned | not planned | not planned | both are faults in today's app. Here the choices are written and applied as they are made: `the_basics_are_written_as_they_are_chosen` |

## Starting, the files, and one copy at a time

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| One Cadent at a time | present | present | present (seven) | `the_second_claim_on_a_name_is_refused`; run |
| A second launch leaves | present | present | present, and asks the first for its settings window over a socket (q) | it also asks the first for its settings window, which today's does only on Linux with no tray |
| A log in the data folder | present | present | present (seven; q) | `cadent-rs.log`; transcripts are left out unless asked for |
| `config.json` as today's writes it: per-key, atomic, unknown keys and hand edits kept | present | present | present (shared tests) | `store::tests` (5); `bench/todays_folder.py` makes one with today's code and the Rust app reads it |
| An unreadable file is never written | present | present | present (shared tests) | `a_file_that_cannot_be_read_is_never_written` |
| A wrong value falls back for the run and is never rewritten | present | present | present (shared tests) | `a_wrong_typed_value_falls_back_to_its_default` |
| The data folder | partial | partial | present: `$XDG_DATA_HOME/Cadent`, and `Cadent Rust` in the preview's packages (q) | the same place and files when built plain. The preview package is compiled to use a folder of its own, `Cadent Rust`. See "Bringing settings over" |
| Run at login | present | partial: written and removed in scratch, never run by macOS | present (seven: written to a scratch folder, read back, removed). In an AppImage it names the AppImage's own file (shared test) | `autostart::tests`, on a scratch key. Under the prototype's own name, so it is not today's entry. Never run by a real login on beast |
| The setting shows the file's value, not the system's | present | present: shared code only | shared code only: not looked at on Linux | as today |

## Installing

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| A per-user installer with no UAC, a Start menu shortcut, a login task, a "Launch" box | partial | n/a | n/a | `packaging/windows/cadent-rust.iss` compiles to a 28.4 MiB installer. It has never been run, on any machine |
| Upgrade and uninstall stop the running app; uninstall asks about the data | partial | n/a | n/a | written in the script after today's; never run |
| A signed installer | missing | missing | n/a | no certificate was used. Mike's |
| The Store listing | not planned for a beta | n/a | n/a | the listing is the Python app's |
| A disk image for Apple silicon | n/a | partial: ad hoc only, never opened from the image | n/a | README, macOS |
| AppImage, tarball and the AUR recipe | n/a | n/a | partial: all three built on q and run in place under a preview's names; the tarball and the AppImage are also built by CI on `ubuntu-24.04`. Nothing installed or released | no Linux package is described |
| A version number | missing | missing | missing | the crates say 0.0.0 |
| The licence of every part, in the package | present | present | present: `notices.py` for the Linux target, 317 crates, none without a text (q) | `packaging/notices.py`: 221 crates on Windows and 234 on macOS, none without a text |
| Built by CI | present | present | present: `rust.yml`'s `package` job has a Linux row, unsigned, an artifact of the run | `rust.yml`'s `package` job, a Windows row and a macOS row. Unsigned (macOS: ad hoc), an artifact of the run |

## Looks and access

| Behaviour | Windows | macOS | Linux | Shown by |
|---|---|---|---|---|
| Follow the system, or light, or dark, as it changes | present | present | present: Plasma's colour scheme changed under an open window, in a nested session | `theme::tests`; captures in both |
| A contrast theme takes over with the system's colours, and the Theme row says why | partial | partial: read, never switched on | partial: read from the portal and drawn in Plasma's colours or a fixed pair, tested as data; never switched on | `a_contrast_theme_overrides_the_setting_with_the_systems_own_colours`, with the colours forced. No contrast theme has been switched on |
| The Windows text-size setting | partial | not planned: Windows only | partial: GNOME's text size is read from the portal; no GNOME to try it on | read and applied: `the_text_size_and_the_animation_setting_come_from_the_system`. Seen only with the scale forced |
| Every control reachable and usable from the keyboard, with a focus ring | present | present | shared tests only (`keyboard.rs`, no screen): no key was pressed in a window on Linux | `keyboard.rs` (13 checks, no screen); Tab order live on the Hotkeys page |
| Every control named for a screen reader | partial | partial: never heard | present: 16 AT-SPI trees, every control named and focusable; a drop-down's chosen row is an element inside it (q). No screen reader was run | every control has a name and a role in the UI Automation tree (`docs/research/settings-window/uia/`). No screen reader has read it |
| Spoken alerts: a setting that restarts something, a download, an undo | missing | missing | missing | nothing raises an alert. See the gaps |
| The pill is not read out | present | present: its panel offers a screen reader nothing; not checked with one | not looked at: the X11 pill is a bare window | it is a bare window with no accessible tree |

## Windows gaps

Nothing in the audit was small enough to fix safely inside this slice without a desktop
to check it on, apart from what the slice already did: the Vulkan loader, the licence
texts, the installer's notification identity. The rest, largest first, with a guess at the
size. None is started.

| Gap | Why it matters for a beta | Size |
|---|---|---|
| The installer has never been run | install, upgrade over itself, uninstall with and without the data, the login task and the shortcut's notification identity are all unproved | an hour on a spare PC or VM, by a person |
| A PC with no `vulkan-1.dll` | the worker should start there now, and that has only been shown by a test switch. `llama-server`'s own Vulkan library is loaded by `llama-server` and was not looked at | an hour on a VM with no GPU driver |
| Notifications are not seen | on beast no tray balloon shows, Cadent's or a script's. Whether the installed app's notifications show, under its own name, needs an install and a look at Settings, Notifications | part of the install check |
| Parakeet v3 (25 languages) | today's app offers it; a person who dictates in another language has nothing here | two to three days: a v3 file for the engine, the language no longer fixed to English, a catalogue row, a measured run |
| Spoken alerts | a blind user is not told that a download finished or an undo is on offer | one to two days, and it needs a screen reader to judge |
| A file edited elsewhere does not reload the vocabulary pane | the pane shows what the file held when it was opened; its writes are per row, so an edit made elsewhere to another row is kept | half a day |
| "N terms past the hint budget" | a note only; correction still applies to every term | half a day, once it is known whether the engine uses the hint at all |
| The pill does not fade | a look, not a function | half a day |
| A version and a mark of its own | 0.0.0 and today's icon | an hour once the numbering is decided |
| A real typing failure, an elevated window, a second display, a contrast theme, a screen reader | each is tested with the condition forced and never met for real | by hand: see the checklist at the top of `rust/README.md` |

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

**Recommended: copy on request now, and take the folder over at retirement.** A beta's
job is to be tried without risk to the app a person relies on, and route 1 is the only
one where the preview cannot touch that app's data. The cost is drift, which a tester can
close by asking again, and a second copy of a cleanup model. At retirement the Rust app
is built with the `Cadent` folder name and needs no import at all, because the formats
are the same. The decision is Mike's.

### What is built

Only route 1's least committal piece: `cadent-speech bring-over --from FOLDER`, in
`rust/src/bring_over.rs`. Nothing in the app calls it: not the first start, not the
wizard, not a button. It has no default folder to read, so the folder must be named.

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

Not done, on purpose: a button in the settings window, any offer at first run, bringing
the speech models, merging vocabulary or snippets term by term, and anything that looks
for today's folder by itself.
