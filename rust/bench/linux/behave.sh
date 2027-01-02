#!/bin/sh
# usage: nest.sh linux/behave.sh <out-dir> [scenario...]   what Cadent does around a dictation, each on the X11 tier inside
#   the nested session, as an X client of a private Xwayland, with the pill photographed by the X server.
#   The notification service is a stand-in (notice_server.py). No audio device is opened: where a scenario needs a
#   microphone that is not a clip, ALSA is given a configuration of its own, for this process only, in which the
#   default device is either nothing at all or ALSA's null device.
# Needs the 110M model under data-pkg (linux/smoke.sh fetches it) and clips/jfk.wav.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; H=$(dirname "$0"); OUT=$1; shift; mkdir -p "$OUT"; BIN=${CADENT_BIN:-$S/bin}
PY=${CADENT_SYSTEM_PYTHON:-/usr/bin/python3}; D=$S/data-behave
mkdir -p "$S/alsa"; : > "$S/alsa/none.conf"; printf 'pcm.!default { type null }\n' > "$S/alsa/null.conf"
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
/usr/lib/at-spi2-registryd >"$OUT/registryd.log" 2>&1 &
R=$!
rm -f "$OUT/notices.log"
$PY $H/notice_server.py "$OUT/notices.log" >"$OUT/notice-server.log" 2>&1 &
N=$!
Xwayland :${XDISPLAY:-79} -shm -geometry 1600x1000 -noreset -ac >"$OUT/xwayland.log" 2>&1 &
X=$!; sleep 2
export DISPLAY=:${XDISPLAY:-79} XDG_SESSION_TYPE=x11; unset WAYLAND_DISPLAY
export CADENT_TEST_SIGNALS=1 CADENT_LOG_TEXT=1 CADENT_UI_NO_MIC=1
fresh() { rm -rf "$D"; mkdir -p "$D/models"; [ -n "$NO_MODEL" ] || ln -s "$S/data-pkg/models/transcribe-cpp" "$D/models/transcribe-cpp"; printf '%s\n' "$1" > "$D/config.json"; }
start() { CADENT_DATA_DIR="${D:?no scratch data folder named: the app is not started on its own}" "$@" "$BIN/cadent" >"$OUT/cadent-$NAME.log" 2>&1 & C=$!; }
ready() { for i in $(seq 1 ${1:-60}); do grep -q 'ready in [0-9]* ms' "$D/cadent-rs.log" 2>/dev/null && return 0; sleep 1; done; return 1; }
quit() { "$BIN/cadent" signal $C quit; sleep 2; }
said() { grep -h "$1" "$D/cadent-rs.log" | sed 's/^[0-9.]* //' | cut -c1-${2:-220}; }
pill() { import -window root -crop 520x90+540+900 +repage "$OUT/pill-$1.png"; }
window() { ps -eo pid,ppid,args | awk -v parent=$C '$2==parent && /cadent-settings/{print $1}' | tail -1; }
tray() { busctl --user get-property org.kde.StatusNotifierItem-$C-1 /StatusNotifierItem org.kde.StatusNotifierItem "$1" 2>/dev/null | cut -c1-200; }
hold() { kill -USR1 $C; sleep ${1:-1.5}; kill -USR2 $C; }
BASE='"stt_model": "parakeet-tdt_ctc-110m", "stt_device": "cpu", "setup_complete": true'
want() { [ -z "$ONLY" ] || echo " $ONLY " | grep -q " $1 "; }
ONLY="$*"

if want paused; then NAME=paused; echo "=== the chord while paused"
  fresh "{ $BASE }"; start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready
  "$BIN/cadent" signal $C pause; sleep 1; echo "tray: $(tray Title)"
  kill -USR1 $C; sleep 0.6; pill paused; kill -USR2 $C; sleep 2
  echo "dictations recorded: $(said 'dictation: audio_s' | wc -l); paused in config.json: $(grep -c '"paused": true' "$D/config.json")"
  quit; fi

if want limit; then NAME=limit; echo "=== recording stops at max_utterance_seconds"
  fresh "{ $BASE, \"max_utterance_seconds\": 3 }"; start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready
  kill -USR1 $C; sleep 8; said 'notice\|dictation: audio_s' 200; kill -USR2 $C; sleep 1
  quit; fi

if want no-microphone; then NAME=no-microphone; echo "=== a microphone that will not open"
  fresh "{ $BASE }"; start env ALSA_CONFIG_PATH="$S/alsa/none.conf" CADENT_ONLY_APP=nothing-at-all; ready
  hold 1.5; sleep 6; said 'audio:\|notice\|dictation: audio_s' 260
  quit; fi

if want silence; then NAME=silence; echo "=== nothing heard, from ALSA's null device"
  fresh "{ $BASE }"; start env ALSA_CONFIG_PATH="$S/alsa/null.conf" CADENT_ONLY_APP=nothing-at-all; ready
  B=$(cat "$OUT/notices.log" 2>/dev/null | wc -l)
  hold 1.5; for i in $(seq 1 40); do grep -q "dictation: audio_s" "$D/cadent-rs.log" && break; sleep 1; done; said 'audio:\|notice\|dictation: audio_s' 260; echo "notices sent for it: $(( $(cat "$OUT/notices.log" 2>/dev/null | wc -l) - B ))"
  quit; fi

if want bad-model; then NAME=bad-model; echo "=== a model that will not load"
  fresh "{ \"stt_model\": \"$D/models/broken.gguf\", \"stt_device\": \"cpu\", \"setup_complete\": true }"; head -c 4096 /dev/urandom > "$D/models/broken.gguf"
  start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; sleep 8
  said 'speech:\|notice' 240; echo "tray title: $(tray Title)"; echo "tray tooltip: $(tray ToolTip)"
  quit; fi

if want unknown-cleanup; then NAME=unknown-cleanup; echo "=== a cleanup model that is not there and cannot be downloaded"
  fresh "{ $BASE, \"cleanup_mode\": true, \"llm_model_path\": \"$D/models/llm/mine.gguf\" }"
  start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready; sleep 4
  said 'cleanup\|notice' 260
  quit; fi

if want modifiers; then NAME=modifiers; echo "=== a modifier still held when the text is ready"
  fresh "{ $BASE }"
  QT_QPA_PLATFORM=xcb kdialog --title "cadent test target" --inputbox "a place for the text to land" >"$OUT/kdialog.log" 2>&1 &
  K=$!; sleep 4; T=$(xdotool search --pid $K --name "cadent test target" | tail -1)
  xdotool windowfocus "$T"; xprop -root -f _NET_ACTIVE_WINDOW 32x -set _NET_ACTIVE_WINDOW "$T"
  start env CADENT_FAKE_MIC="$S/clips/jfk.wav" QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1; ready
  if [ "$(xdotool getwindowpid "$(xdotool getwindowfocus)")" = "$K" ]; then
    hold 1.5; xdotool keydown Shift_L; sleep 6; xdotool keyup Shift_L; sleep 3
    said 'dictation: audio_s\|inject' 240
  else echo "the focus is not the target's: nothing dictated"; fi
  kill $K 2>/dev/null; quit; fi

act() { $PY $H/atspi_act.py "$@" 2>/dev/null | tail -1; }
tree() { $PY $H/atspi.py $(window) 2>/dev/null; }
open_settings() { kill -XCPU $C; sleep ${1:-4}; }
mine() { [ "$(xdotool getwindowpid "$(xdotool getwindowfocus)" 2>/dev/null)" = "$1" ]; }
focus() { for id in $(xdotool search --pid $1 2>/dev/null); do xdotool windowfocus $id 2>/dev/null; done; }

if want wizard; then NAME=wizard; echo "=== first start with no model: the wizard"
  NO_MODEL=1 fresh '{ "stt_model": "parakeet-tdt_ctc-110m", "stt_device": "cpu" }'
  start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; sleep 6
  echo "window: $(ps -eo ppid,args | awk -v parent=$C '$1==parent && /cadent-settings/' | grep -o -e '--window [a-z]*')"
  echo "downloads started unasked: $(said 'download:' | wc -l); tray: $(tray Title)"
  echo "menu: $($PY $H/../tray_menu.py org.kde.StatusNotifierItem-$C-1 2>/dev/null | grep -c 'Finish setup')x Finish setup…"
  hold 1; sleep 2; echo "dictations before setup: $(said 'dictation: audio_s' | wc -l)"; said "notice.*setup" 200 | tail -1
  act press cadent-settings button Next; sleep 1; act press cadent-settings button Next; sleep 1
  echo "model page: $(tree | grep -c "Step 3 of 5") ; Next: $(tree | grep "button name='Next'" | grep -c ' enabled') enabled"
  act press cadent-settings button "Download model"; sleep 0.3
  W=$(window); focus $W; if mine $W; then xdotool key Escape; echo "Escape sent to the wizard while it downloads"; fi
  for i in $(seq 1 60); do tree | grep "button name='Next'" | grep -q ' enabled' && break; sleep 1; done
  echo "wizard still there: $(window | wc -l); model: $(ls "$D/models/transcribe-cpp/" 2>/dev/null | tr '\n' ' '); Next: $(tree | grep "button name='Next'" | grep -c ' enabled') enabled"
  said 'download:' 160
  act press cadent-settings button Next; sleep 2; echo "hotkey page: $(tree | grep -c 'Step 4 of 5')"
  ready 30; hold 1.5; sleep 8; echo "the page says: $(tree | grep "label name=" | sed -n '4,5p' | sed 's/^ *//' | cut -c1-160 | tr '\n' '|')"
  said 'dictation: audio_s' 150
  act press cadent-settings button Next; sleep 2; echo "last page: $(tree | grep 'Step 5 of 5\|button name' | sed 's/^ *//' | cut -c1-70 | tr '\n' '|')"
  act press cadent-settings button Finish; sleep 3
  echo "wizard gone: $(window | wc -l) windows; setup_complete: $(grep -c '"setup_complete": true' "$D/config.json"); menu still offers Finish setup: $($PY $H/../tray_menu.py org.kde.StatusNotifierItem-$C-1 2>/dev/null | grep -c 'Finish setup')"
  quit
  echo "--- left unfinished"
  NO_MODEL=1 fresh '{ "stt_model": "parakeet-tdt_ctc-110m", "stt_device": "cpu" }'
  start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; sleep 6
  act press cadent-settings button Next; sleep 1; act press cadent-settings button Next; sleep 1; act press cadent-settings button "Skip for now"; sleep 1
  tree | grep "button name" | sed 's/^ *//' | cut -c1-60 | tr '\n' '|'; echo
  act press cadent-settings button "Skip for now"; sleep 1; act press cadent-settings button Finish; sleep 3
  echo "windows: $(window | wc -l); Cadent still running: $(kill -0 $C 2>/dev/null && echo yes); menu offers Finish setup: $($PY $H/../tray_menu.py org.kde.StatusNotifierItem-$C-1 2>/dev/null | grep -c 'Finish setup'); tray: $(tray Title)"
  quit; fi

if want chords; then NAME=chords; echo "=== a chord recorded from the real tap, and applied with no restart"
  fresh "{ $BASE }"; start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready
  open_settings; act press cadent-settings "page tab" Hotkeys; sleep 2
  act press cadent-settings button "Dictation hotkey: Ctrl+Super"; sleep 1
  echo "the button reads: $(tree | grep 'Dictation hotkey\|Press your keys\|Release to set' | sed 's/^ *//' | cut -c1-90 | tr '\n' '|')"
  W=$(window); focus $W; if mine $W; then xdotool key ctrl+shift+F9; sleep 2; fi
  echo "config.json: $(grep '"hotkey"' "$D/config.json")"; echo "dictations while recording: $(said 'dictation: audio_s' | wc -l)"; said 'hotkey: now' 120
  echo "--- the new chord, held on the keyboard of the private X server"
  if mine $W; then xdotool keydown ctrl+shift+F9; sleep 1.5; xdotool keyup ctrl+shift+F9; sleep 8; fi
  said 'dictation: audio_s' 150 | tail -1
  echo "--- the minimum hold, set in the window"
  $PY - $(window) <<'PYEOF'
import sys, gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi
Atspi.init()
desktop = Atspi.get_desktop(0)
def walk(node):
    if node is None: return
    yield node
    for i in range(node.get_child_count()): yield from walk(node.get_child_at_index(i))
for i in range(desktop.get_child_count()):
    app = desktop.get_child_at_index(i)
    if app and app.get_process_id() == int(sys.argv[1]):
        for node in walk(app):
            if node.get_role_name() == "spin button":
                print("set through AT-SPI's Value:", node.get_value_iface().set_current_value(450.0))
PYEOF
  sleep 2; echo "config.json: $(grep '"min_hold_ms"' "$D/config.json")"; said 'hotkey: now' 120 | tail -1
  echo "--- Ctrl+Alt+F9, which Linux keeps"
  act press cadent-settings button "Dictation hotkey: Ctrl+Shift+F9"; sleep 1
  if mine $W; then xdotool key ctrl+alt+F9; sleep 2; fi
  echo "config.json: $(grep '"hotkey"' "$D/config.json")"; tree | grep -i 'console' | sed 's/^ *//' | cut -c1-140
  quit; fi

if want download; then NAME=download; echo "=== a download: progress in the tray, cancel, carry on, and another model picked meanwhile"
  NO_MODEL=1 fresh '{ "stt_device": "cpu", "setup_complete": true }'
  start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all
  for i in 1 2 3 4 5 6; do sleep 0.4; echo "tray: $(tray Title) | $(tray ToolTip | cut -c1-110)"; done
  $PY $H/../tray_menu.py org.kde.StatusNotifierItem-$C-1 "Cancel download" 2>&1 | tail -1; sleep 2
  ls -l "$D/models/transcribe-cpp/" | awk 'NR>1{print $5, $9}'; said 'download:\|notice' 200 | tail -4
  quit
  echo "--- started again"
  start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all CADENT_UI_DO="nav,2,;stt_model,0,"; sleep 1.2
  said 'download:' 160 | tail -1
  echo "--- the small model picked in the window while the first is on its way"; open_settings 5
  echo "config.json: $(grep '"stt_model"' "$D/config.json")"; said 'download:\|speech:' 200 | tail -6
  ready 60; ls -l "$D/models/transcribe-cpp/" | awk 'NR>1{print $5, $9}'
  quit; fi

if want last-resort; then NAME=last-resort; echo "=== when nothing can insert: no paste rung, and typing fails"
  fresh "{ $BASE }"
  start env -u DISPLAY WAYLAND_DISPLAY=wl-nest XDG_SESSION_TYPE=wayland CADENT_PASTE=none CADENT_TEST_TYPING_FAILS=1 CADENT_FAKE_MIC="$S/clips/jfk.wav"; ready
  hold 1.5; sleep 8; said 'dictation: audio_s\|notice' 240
  quit; fi

if want restore; then NAME=restore; echo "=== the clipboard after a paste"
  fresh "{ $BASE, \"injection_method\": \"clipboard\" }"
  QT_QPA_PLATFORM=xcb kdialog --title "cadent test target" --inputbox "a place for the text to land" >"$OUT/kdialog.log" 2>&1 &
  K=$!; sleep 4; T=$(xdotool search --pid $K --name "cadent test target" | tail -1)
  start env CADENT_FAKE_MIC="$S/clips/jfk.wav" QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1; ready
  for held in "text words-that-were-there" picture; do
    QT_QPA_PLATFORM=xcb $PY $H/xclip.py $held >/dev/null 2>&1 & O=$!; sleep 2
    echo "before: $(QT_QPA_PLATFORM=xcb $PY $H/xclip.py show | tr '\n' ' ' | cut -c1-150)"
    xdotool windowfocus "$T"; xprop -root -f _NET_ACTIVE_WINDOW 32x -set _NET_ACTIVE_WINDOW "$T"
    if mine $K; then hold 1.5; sleep 9; fi
    said 'dictation: audio_s' 130 | tail -1
    echo "after:  $(QT_QPA_PLATFORM=xcb $PY $H/xclip.py show | tr '\n' ' ' | cut -c1-150)"
    kill $O 2>/dev/null
  done
  kill $K 2>/dev/null; quit; fi

if want history; then NAME=history; echo "=== the history window, worked"
  fresh "{ $BASE }"; $PY $H/ui_data.py "$D" ; printf '{ %s }\n' "$BASE" > "$D/config.json"
  start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready
  kill -VTALRM $C; sleep 4; rows() { tree | grep -c 'list item'; }
  echo "rows: $(rows)"
  act set cadent-settings entry "milk"; sleep 2; echo "rows matching milk: $(rows): $(tree | grep 'list item' | sed 's/^ *//' | cut -c1-90)"
  act set cadent-settings entry ""; sleep 2; echo "rows with the search cleared: $(rows)"
  act press cadent-settings "list item" "2026-12-30 10:05, org.mozilla.firefox, cleaned, The meeting is moved to Thursday at ten."; sleep 1
  act press cadent-settings button "Copy raw"; sleep 1; echo "after Copy raw: $(QT_QPA_PLATFORM=xcb $PY $H/xclip.py show | tail -1)"
  act press cadent-settings button "Copy cleaned"; sleep 1; echo "after Copy cleaned: $(QT_QPA_PLATFORM=xcb $PY $H/xclip.py show | tail -1)"
  act press cadent-settings button Delete; sleep 2; echo "rows after Delete: $(rows); in history.db: $($PY -c "import sqlite3,sys; print(sqlite3.connect(sys.argv[1]).execute('select count(*) from dictations').fetchone()[0])" "$D/history.db")"
  hold 1.5; sleep 8; echo "rows after a dictation: $(rows)"
  act press cadent-settings button "Delete all…"; sleep 1; echo "the question: $(tree | grep 'cannot be undone' | sed 's/^ *//' | cut -c1-90)"
  act press cadent-settings button "Delete all"; sleep 2; echo "rows after Delete all: $(rows); in history.db: $($PY -c "import sqlite3,sys; print(sqlite3.connect(sys.argv[1]).execute('select count(*) from dictations').fetchone()[0])" "$D/history.db")"
  quit; fi

if want overlay; then NAME=overlay; echo "=== the pill moved from the window"
  fresh "{ $BASE }"; start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all CADENT_UI_DO="overlay_move,0,;map,0,0.2,0.3"; ready
  open_settings; echo "the card: $(tree | grep -i 'Drag the pill\|button name' | sed 's/^ *//' | cut -c1-64 | tr '\n' '|')"
  echo "config.json while it is being moved: $(grep -c 'overlay_position_custom": true' "$D/config.json") custom"
  import -window root -resize 50% "$OUT/overlay-1-moving.png"
  act press cadent-settings button Done; sleep 2
  echo "after Done: $(grep 'overlay' "$D/config.json" | tr -d '\n')"
  kill $(window); sleep 2
  kill -USR1 $C; sleep 0.8; import -window root "$OUT/overlay-2-where-it-was-put.png"; kill -USR2 $C; sleep 3
  echo "the pill on a 1600 by 1000 screen, as width x height + left + top: $(magick "$OUT/overlay-2-where-it-was-put.png" -trim -format '%wx%h%X%Y' info:)"
  magick "$OUT/overlay-2-where-it-was-put.png" -resize 50% "$OUT/overlay-2-where-it-was-put.png"
  quit; fi

if want unreadable; then NAME=unreadable; echo "=== a config.json that cannot be read"
  fresh 'this is { not json'; start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready
  echo "tray: $(tray Title)"; open_settings
  tree | grep -i "couldn't be read\|start fresh\|Open config" | sed 's/^ *//' | cut -c1-200
  hold 1.5; sleep 6; echo "config.json after a dictation: $(head -c 40 "$D/config.json")"
  act press cadent-settings button "Back it up and start fresh"; sleep 2
  echo "after: $(ls "$D" | grep -c 'config.*json') config files: $(ls "$D" | grep config | tr '\n' ' '); banner: $(tree | grep -c "couldn't be read")"
  quit; fi

if want outside; then NAME=outside; echo "=== config.json edited outside Cadent, and holding a value that is not valid"
  fresh "{ $BASE, \"hotkey_mode\": \"sometimes\" }"; start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready
  open_settings; act press cadent-settings "page tab" Hotkeys; sleep 2
  tree | grep -i "isn't valid" | sed 's/^ *//' | cut -c1-200
  $PY -c "import json,sys; p=sys.argv[1]; d=json.load(open(p)); d['min_hold_ms']=700; d['hotkey_mode']='hold'; open(p,'w').write(json.dumps(d, indent=2))" "$D/config.json"; sleep 3
  tree | grep -i "will apply\|there is" | sed 's/^ *//' | cut -c1-220
  quit; fi

if want no-tray; then NAME=no-tray; echo "=== no tray host, and then one"
  fresh "{ $BASE }"; start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready
  open_settings; echo "session: $(ps -eo ppid,args | awk -v parent=$C '$1==parent && /cadent-settings/' | grep -o -e '--session [^ ]*')"
  tree | grep -i "No system tray\|Pause dictation\|Quit Cadent\|name='Pause\|name='Quit" | sed 's/^ *//' | cut -c1-200
  kill $(window); sleep 2
  $PY $H/tray_host.py >"$OUT/tray-host.log" 2>&1 & TH=$!; sleep 2
  echo "a tray host, as Cadent asks: $("$BIN/cadent" tray-host)"
  open_settings; echo "with a host, session: $(ps -eo ppid,args | awk -v parent=$C '$1==parent && /cadent-settings/' | grep -o -e '--session [^ ]*'); the row: $(tree | grep -c 'No system tray')"
  kill $(window) $TH; sleep 2
  open_settings; act press cadent-settings "check box" "Pause dictation"; sleep 2; echo "after Pause in the window: paused $(grep -c '"paused": true' "$D/config.json"); tray: $(tray Title)"
  act press cadent-settings button "Quit Cadent"; sleep 3; echo "after Quit in the window: Cadent running: $(kill -0 $C 2>/dev/null && echo yes || echo no)"
  kill -0 $C 2>/dev/null && quit; fi

if want login; then NAME=login; echo "=== start at login, ticked in the window"
  fresh "{ $BASE }"; start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready
  ID=$("$BIN/cadent" desktop-entry x | sed -n 's/^Icon=//p'); [ "$ID" = com.mikeallisonjs.cadent ] && ID=com.mikeallisonjs.cadent.rs-prototype
  E="$XDG_CONFIG_HOME/autostart/$ID.desktop"; rm -f "$E"
  open_settings; act press cadent-settings "check box" "Start at login"; sleep 2
  echo "entry: $(grep -c . "$E" 2>/dev/null) lines: $(grep 'Exec=' "$E" 2>/dev/null | cut -c1-150)"; echo "autostart in config.json: $(grep '"autostart"' "$D/config.json")"
  rm -f "$E"; sleep 2; echo "the entry removed behind its back; the box: $(tree | grep "check box name='Start at login'" | grep -c checked) checked"
  act press cadent-settings "check box" "Start at login"; sleep 2; echo "unticked: $(grep '"autostart"' "$D/config.json"); entry exists: $(ls "$E" 2>/dev/null | wc -l)"
  quit; rm -f "$E"; fi

if want meter; then NAME=meter; echo "=== the level meter, on ALSA's null device"
  fresh "{ $BASE }"; start env -u CADENT_UI_NO_MIC ALSA_CONFIG_PATH="$S/alsa/null.conf" CADENT_ONLY_APP=nothing-at-all; ready
  listening() { W=$(window); cat /proc/$W/task/*/comm 2>/dev/null | grep -c 'cadent-audio\|cpal'; }
  open_settings; echo "General: $(listening) listening thread(s): $(cat /proc/$(window)/task/*/comm | sort | uniq -c | tr '\n' ' ')"
  act press cadent-settings "page tab" Hotkeys >/dev/null; sleep 2; echo "Hotkeys: $(listening)"
  act press cadent-settings "page tab" General >/dev/null; sleep 2; echo "General again: $(listening)"
  kill -USR1 $C; sleep 1; echo "while a dictation records: $(listening)"; kill -USR2 $C; sleep 2; echo "after it: $(listening)"; sleep 8; said 'audio:\|dictation: audio_s' 200 | tail -2
  quit; fi

if want not-read; then NAME=not-read; echo "=== the pill and the accessibility bus"
  fresh "{ $BASE }"; start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready
  kill -USR1 $C; sleep 0.8; pill recording
  echo "on the accessibility bus while the pill shows: $($PY $H/atspi_act.py list 2>/dev/null | awk '{print $1}' | tr '\n' ' ')"
  echo "X windows of the resident process: $(xdotool search --pid $C 2>/dev/null | wc -l)"
  kill -USR2 $C; sleep 4; quit; fi

if want fade; then NAME=fade; echo "=== the pill coming and going"
  watch() { for i in $(seq 1 ${1:-14}); do P=$(xdotool search --name "Cadent pill" 2>/dev/null | head -1)
      [ -n "$P" ] && printf '%s/%s ' "$(xprop -id $P _NET_WM_WINDOW_OPACITY 2>/dev/null | awk '{printf "%.2f", $NF/4294967295}')" "$(xdotool getwindowgeometry $P 2>/dev/null | awk '/Geometry/{print $2}' | cut -dx -f1)$(xprop -id $P WM_STATE >/dev/null 2>&1; xwininfo_mapped=; DISPLAY=$DISPLAY xdotool search --onlyvisible --name "Cadent pill" >/dev/null 2>&1 && echo v || echo h)"; done; echo; }
  for motion in on off; do
    fresh "{ $BASE, \"paused\": true }"
    if [ $motion = off ]; then kwriteconfig6 --file kdeglobals --group KDE --key AnimationDurationFactor 0; else rm -f "$XDG_CONFIG_HOME/kdeglobals"; fi
    start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready; sleep 2
    echo "--- the desktop's animations $motion ($(busctl --user call org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.Settings ReadAll as 1 org.freedesktop.appearance | grep -o '"reduced-motion" u [0-9]'))"
    echo "opacity/width and v for on screen, as 'Paused' comes (it is asked for once) and goes:"
    kill -USR1 $C; watch 40
    "$BIN/cadent" signal $C pause; sleep 1
    echo "as recording starts, which is at once, then the narrower 'Transcribing', then gone:"
    kill -USR1 $C; watch 6; kill -USR2 $C; watch 40
    quit
  done
  rm -f "$XDG_CONFIG_HOME/kdeglobals"; fi

if want displays; then NAME=displays; echo "=== two monitors side by side, as RandR lists them"
  $PY $H/monitors.py cadent-left:800x1000+0+0 cadent-right:800x1000+800+0; echo "the server lists: $($PY $H/monitors.py --list)"
  fresh "{ $BASE, \"paused\": true }"
  QT_QPA_PLATFORM=xcb kdialog --title "cadent test target" --inputbox "a window to have the focus" >"$OUT/kdialog.log" 2>&1 &
  K=$!; sleep 4; T=$(xdotool search --pid $K --name "cadent test target" | tail -1)
  start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready; sleep 1
  where() { P=$(xdotool search --name "Cadent pill" 2>/dev/null | head -1); xdotool getwindowgeometry $P | awk '/Position/{p=$2} /Geometry/{g=$2} END{print g " at " p}'; }
  for spot in "1000 300" "100 300"; do
    xdotool windowmove "$T" $spot; xdotool windowfocus "$T"; xprop -root -f _NET_ACTIVE_WINDOW 32x -set _NET_ACTIVE_WINDOW "$T"; sleep 0.5
    kill -USR1 $C; sleep 0.8; echo "the focused window at $spot: the pill is $(where)"; kill -USR2 $C; sleep 4
  done
  kill $K 2>/dev/null; quit; $PY $H/monitors.py --delete cadent-left cadent-right; echo "afterwards the server lists: $($PY $H/monitors.py --list)"; fi

if want override; then NAME=override; echo "=== a rule for an app, named by its desktop file"
  QT_QPA_PLATFORM=xcb kwrite >"$OUT/kwrite.log" 2>&1 &
  K=$!; sleep 8; T=$(xdotool search --pid $K --class kwrite | tail -1)
  echo "its window class: $(xprop -id "$T" WM_CLASS | cut -d= -f2)"
  for rule in none notify-only; do
    if [ $rule = none ]; then fresh "{ $BASE }"; else fresh "{ $BASE, \"app_overrides\": [ { \"process\": \"org.kde.kwrite\", \"strategy\": \"$rule\" } ] }"; fi
    xdotool windowfocus "$T"; xprop -root -f _NET_ACTIVE_WINDOW 32x -set _NET_ACTIVE_WINDOW "$T"
    start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=org.kde.kwrite; ready
    if [ "$(xdotool getwindowpid "$(xdotool getwindowfocus)")" = "$K" ]; then
      hold 1.5; sleep 9; echo "rule $rule: $(said 'dictation: audio_s' 260 | grep -o 'inject_ms.*')"
    else echo "the focus is not the target's: nothing dictated"; fi
    quit
  done
  kill $K 2>/dev/null; fi

if want keys; then NAME=keys; echo "=== the window worked from the keyboard"
  fresh "{ $BASE }"; start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready
  open_settings; W=$(window); focus $W
  focused() { tree | grep ' focused' | grep -v '^ *frame' | sed 's/^ *//' | cut -c1-${1:-60}; }
  key() { focus $W; if mine $W; then xdotool key "$1"; sleep 0.5; else echo "the focus is not the window's: no key sent"; fi; }
  for i in $(seq 1 11); do key Tab; echo "Tab: $(focused)"; done
  key shift+Tab; echo "Shift+Tab: $(focused)"
  chosen() { tree | grep 'page tab name' | grep ' selected' | sed "s/^ *page tab name='//; s/' .*//"; }
  key Tab; key Down; echo "Down in the sections: $(chosen)"; key Up; echo "Up: $(chosen)"
  for i in 1 2 3 4 5; do key Tab; done; echo "five more: $(focused 50)"
  overlay() { grep -o '"show_overlay": [a-z]*' "$D/config.json" || echo "not in config.json"; }
  import -window root -crop 940x680+0+0 +repage "$OUT/keys-focus-ring.png"
  key space; echo "Space: $(overlay)"; key space; echo "Space again: $(overlay)"
  key Tab; key Tab; echo "two more: $(focused 40)"
  key Return; sleep 1; echo "Enter: the card has $(tree | grep -c "button name='Done'") Done button"
  key Escape; sleep 1; echo "Escape: the card has $(tree | grep -c "button name='Done'") Done button; custom position in config.json: $(grep -c 'overlay_position_custom": true' "$D/config.json")"
  kill $W; quit; fi

if want panes; then NAME=panes; echo "=== the panes' own buttons"
  fresh "{ $BASE }"; start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready
  rows() { tree | grep "list item name" | sed "s/^ *list item name='//; s/' \[.*//" | cut -c1-60 | tr '\n' '|'; }
  open_settings; W=$(window); act press cadent-settings "page tab" "Vocabulary & snippets" >/dev/null; sleep 2
  enter() { focus $W; act focus cadent-settings entry "$1" >/dev/null; sleep 0.3; if mine $W; then xdotool key Return; sleep 1; else echo "the focus is not the window's: no key sent"; fi; }
  for term in Kubernetes Wayland; do
    act press cadent-settings button "Add term" >/dev/null; sleep 1; act fill cadent-settings entry Term "$term" >/dev/null; enter Term; done
  echo "two terms added: $(rows)"; echo "vocabulary.json: $(tr -d '\n ' < "$D/vocabulary.json" | grep -o '"terms":.*' | cut -c1-90)"
  act press cadent-settings "list item" Kubernetes >/dev/null; sleep 1; act press cadent-settings button "Move down" >/dev/null; sleep 1
  echo "Kubernetes moved down: $(rows)"
  act press cadent-settings button Remove >/dev/null; sleep 1
  echo "removed: $(rows) the window says: $(tree | grep -i 'removed' | head -1 | sed 's/^ *//' | cut -c1-70)"
  U=$(tree | grep "name='Undo'" | sed 's/^ *//; s/ name=.*//'); act press cadent-settings "$U" Undo >/dev/null; sleep 1
  echo "undone: $(rows)"
  focus $W; act focus cadent-settings button "Open vocabulary.json" >/dev/null; sleep 0.3
  for i in 1 2 3 4; do if mine $W; then xdotool key Tab; sleep 0.5; fi; tree | grep ' focused' | grep -q "Add snippet" && break; done
  echo "Tab from the last control in view reached: $(tree | grep ' focused' | grep -v '^ *frame' | sed 's/^ *//' | cut -c1-40)"
  if mine $W; then xdotool key Return; sleep 1; fi
  echo "a snippet added: $(rows) snippets.json: $(tr -d '\n ' < "$D/snippets.json" 2>/dev/null | grep -o '"newtrigger[^,}]*')"
  act press cadent-settings "page tab" "App overrides" >/dev/null; sleep 2
  act fill cadent-settings entry "Add app" "org.kde.kwrite" >/dev/null; sleep 0.5; act press cadent-settings button "Add app" >/dev/null; sleep 1
  echo "an app added: $(rows) config.json: $(grep -A3 '"app_overrides"' "$D/config.json" | tr -d '\n ' | cut -c1-110)"
  act press cadent-settings button Remove >/dev/null; sleep 1; echo "removed: $(rows)"
  U=$(tree | grep "name='Undo'" | sed 's/^ *//; s/ name=.*//'); act press cadent-settings "$U" Undo >/dev/null; sleep 1; echo "undone: $(rows)"
  hold 1.5; sleep 9; act press cadent-settings "page tab" "History" >/dev/null; sleep 2
  echo "the History pane: $(rows)"
  I=$(tree | grep "list item" | head -1 | sed "s/^ *list item name='//; s/' \[.*//"); act press cadent-settings "list item" "$I" >/dev/null; sleep 1
  act press cadent-settings button Copy >/dev/null; sleep 1; echo "Copy put on the clipboard: $(QT_QPA_PLATFORM=xcb $PY $H/xclip.py show 2>/dev/null | tail -1 | cut -c1-90)"
  act press cadent-settings "page tab" "General" >/dev/null; sleep 2; focus $W; act focus cadent-settings "combo box" Theme >/dev/null; sleep 0.3
  if mine $W; then xdotool key Down; sleep 1; fi; echo "Down on Theme: $(grep -o '"theme": "[a-z]*"' "$D/config.json")"
  quit; fi

if want ink; then NAME=ink; echo "=== the tray mark's ink as the desktop's colour scheme changes"
  ink() { busctl --user --json=short get-property org.kde.StatusNotifierItem-$C-1 /StatusNotifierItem org.kde.StatusNotifierItem IconPixmap | $PY -c '
import json, sys
width, height, data = json.load(sys.stdin)["data"][0]
inks = {tuple(data[i + 1:i + 4]) for i in range(0, len(data), 4) if data[i]}
print(f"{width}x{height}", "ink", " ".join("#%02x%02x%02x" % ink for ink in sorted(inks)))'; }
  scheme() { busctl --user call org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.Settings ReadOne ss org.freedesktop.appearance color-scheme | awk '{print $NF}'; }
  plasma-apply-colorscheme BreezeLight >/dev/null 2>&1; sleep 3
  fresh "{ $BASE }"; start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready
  echo "started under color-scheme $(scheme): $(ink)"
  plasma-apply-colorscheme BreezeDark >/dev/null 2>&1; sleep 4; echo "changed to color-scheme $(scheme): $(ink)"
  plasma-apply-colorscheme BreezeLight >/dev/null 2>&1; sleep 4; echo "and back to color-scheme $(scheme): $(ink)"
  quit; fi

if want early; then NAME=early; echo "=== the chord before the speech model is ready"
  NO_MODEL=1 fresh '{ "stt_model": "parakeet-tdt-0.6b-v3", "stt_device": "cpu", "setup_complete": true }'
  mkdir -p "$D/models"; ln -s "$S/models-v3" "$D/models/transcribe-cpp"
  start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all
  for i in $(seq 1 200); do grep -q 'hotkey bound' "$D/cadent-rs.log" 2>/dev/null && break; sleep 0.05; done
  kill -USR1 $C; sleep 0.3; kill -USR2 $C; sleep 4
  echo "the log, in its own order:"; said 'ready in\|notice\|dictation: audio_s' 200
  quit; fi

if want unfinished; then NAME=unfinished; echo "=== the chord before setup is finished"
  NO_MODEL=1 fresh '{ "stt_model": "parakeet-tdt_ctc-110m", "stt_device": "cpu" }'
  start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; sleep 6
  hold 1; sleep 3; echo "dictations: $(said 'dictation: audio_s' | wc -l); downloads: $(said 'download:' | wc -l)"
  said 'notice' 200 | tail -2; grep -h -i 'setup' "$OUT/notices.log" | tail -1 | cut -c1-200
  quit; fi

if want alerts; then NAME=alerts; echo "=== what the windows announce over AT-SPI"
  fresh "{ $BASE }"; start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready
  open_settings; act press cadent-settings "page tab" Hotkeys >/dev/null; sleep 2; W=$(window)
  $PY $H/alerts.py $W 14 >"$OUT/alerts-settings.txt" 2>/dev/null & L=$!; sleep 2
  $PY - $W <<'PYEOF'
import sys, gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi
Atspi.init()
desktop = Atspi.get_desktop(0)
def walk(node):
    if node is None: return
    yield node
    for i in range(node.get_child_count()): yield from walk(node.get_child_at_index(i))
for i in range(desktop.get_child_count()):
    app = desktop.get_child_at_index(i)
    if app and app.get_process_id() == int(sys.argv[1]):
        for node in walk(app):
            if node.get_role_name() == "spin button":
                node.get_value_iface().set_current_value(350.0)
PYEOF
  sleep 3; act press cadent-settings button "Dictation hotkey: Ctrl+Super" >/dev/null; sleep 1
  focus $W; if mine $W; then xdotool key a; fi; sleep 3
  wait $L; cat "$OUT/alerts-settings.txt" | cut -c1-200
  quit
  echo "--- the wizard"
  CADENT_UI_NO_MIC=1 "$BIN/cadent-settings" --data-dir "$D" --window wizard >"$OUT/wizard.log" 2>&1 & WZ=$!; sleep 4
  $PY $H/alerts.py $WZ 8 >"$OUT/alerts-wizard.txt" 2>/dev/null & L=$!; sleep 2
  act press cadent-settings button Next >/dev/null; sleep 2; act press cadent-settings button Next >/dev/null; sleep 2
  wait $L; cat "$OUT/alerts-wizard.txt" | cut -c1-200; kill $WZ 2>/dev/null; wait $WZ 2>/dev/null; sleep 2; fi

if want reload; then NAME=reload; echo "=== vocabulary.json edited elsewhere while its pane is open"
  fresh "{ $BASE }"; printf '{ "terms": [ "Cadent" ] }\n' > "$D/vocabulary.json"
  start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready
  open_settings; act press cadent-settings "page tab" "Vocabulary & snippets"; sleep 2
  echo "before: $(tree | grep 'list item' | sed 's/^ *//' | cut -c1-80 | tr '\n' '|')"
  printf '{ "terms": [ { "term": "Kubernetes", "soundsLike": ["cooper netties"] }, { "term": "Wayland" } ] }\n' > "$D/vocabulary.json"; sleep 3
  echo "after: $(tree | grep 'list item' | sed 's/^ *//' | cut -c1-80 | tr '\n' '|')"
  quit; fi

if want v3; then NAME=v3; echo "=== Parakeet v3, fetched and run on the processor"
  NO_MODEL=1 fresh '{ "stt_model": "parakeet-tdt-0.6b-v3", "stt_device": "cpu", "setup_complete": true }'
  [ -d "$S/models-v3" ] && { mkdir -p "$D/models"; ln -s "$S/models-v3" "$D/models/transcribe-cpp"; }
  start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready 240
  ls -l "$D/models/transcribe-cpp/" | awk 'NR>1{print $5, $9}'
  hold 1.5; sleep 25; said 'download: speech model is\|speech:\|dictation: text' 240
  quit
  [ -d "$S/models-v3" ] || { mkdir -p "$S/models-v3"; mv "$D/models/transcribe-cpp/"*v3* "$S/models-v3/" 2>/dev/null; }; fi

if want arrived; then NAME=arrived; echo "=== a first start that brings settings from a made-up Cadent folder (bench/todays_folder.py)"
  REPO=$(cd "$H/../../.." && pwd); OLD=$S/todays-folder-behave; case "$OLD" in *scratch*) rm -rf "$OLD";; esac
  (cd "$REPO" && env -u WAYLAND_DISPLAY -u DISPLAY -u DBUS_SESSION_BUS_ADDRESS XDG_SESSION_TYPE=tty "${CADENT_PY:-$REPO/.venv/bin/python}" rust/bench/todays_folder.py "$OLD" >/dev/null)
  sed -i 's/"cleanup_mode": true/"cleanup_mode": false/; s/"stt_model": "[^"]*"/"stt_model": "parakeet-tdt_ctc-110m"/; s/"stt_device": "[^"]*"/"stt_device": "cpu"/' "$OLD/config.json"
  BEFORE=$(cd "$OLD" && find . -type f | sort | xargs sha256sum | sha256sum)
  rm -rf "$D"; mkdir -p "$D/models"; ln -s "$S/data-pkg/models/transcribe-cpp" "$D/models/transcribe-cpp"
  B=$(cat "$OUT/notices.log" 2>/dev/null | wc -l)
  start env CADENT_BRING_OVER_FROM="$OLD" CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready; sleep 7
  said 'first start' 400
  echo "windows: $(window | wc -l); setup_complete: $(grep -c '"setup_complete": true' "$D/config.json"); autostart in config.json: $(grep -c '"autostart"' "$D/config.json"); login entries: $(ls "$XDG_CONFIG_HOME/autostart" 2>/dev/null | wc -l); permission notices: $(said 'permission: still owed' | wc -l)"
  tail -n +$((B + 1)) "$OUT/notices.log" | grep 'came with you' | awk '{ print "the notice, as the service got it (" length($0) " characters with its title): " $0 }' | cut -c1-520
  hold 1.5; sleep 6; said 'dictation: audio_s' 200; quit
  : > "$D/cadent-rs.log"; start env CADENT_BRING_OVER_FROM="$OLD" CADENT_ONLY_APP=nothing-at-all; ready; sleep 2
  echo "a second start: $(said 'first start' | wc -l) 'first start' lines; windows: $(window | wc -l)"; quit
  [ "$BEFORE" = "$(cd "$OLD" && find . -type f | sort | xargs sha256sum | sha256sum)" ] && echo "the made-up folder hashes as before" || echo "the made-up folder CHANGED"; fi

if want away; then NAME=away; echo "=== a microphone brought from Cadent that is not connected: kept, the default records, said once"
  REPO=$(cd "$H/../../.." && pwd); OLD=$S/todays-folder-behave; case "$OLD" in *scratch*) rm -rf "$OLD";; esac
  (cd "$REPO" && env -u WAYLAND_DISPLAY -u DISPLAY -u DBUS_SESSION_BUS_ADDRESS XDG_SESSION_TYPE=tty "${CADENT_PY:-$REPO/.venv/bin/python}" rust/bench/todays_folder.py "$OLD" >/dev/null)
  sed -i 's/"cleanup_mode": true/"cleanup_mode": false/; s/"stt_model": "[^"]*"/"stt_model": "parakeet-tdt_ctc-110m"/; s/"stt_device": "[^"]*"/"stt_device": "cpu"/; s/"input_device": [^,]*,/"input_device": "Blue Yeti: USB Audio (hw:2,0)",/' "$OLD/config.json"
  echo "in Cadent's folder: $(grep -o '"input_device": "[^"]*"' "$OLD/config.json")"
  rm -rf "$D"; mkdir -p "$D/models"; ln -s "$S/data-pkg/models/transcribe-cpp" "$D/models/transcribe-cpp"
  B=$(cat "$OUT/notices.log" 2>/dev/null | wc -l)
  start env CADENT_BRING_OVER_FROM="$OLD" ALSA_CONFIG_PATH="$S/alsa/null.conf"; ready; sleep 3
  said 'first start' 400; echo "here: $(grep -o '"input_device": "[^"]*"' "$D/config.json")"
  hold 1.5; sleep 5; hold 1.5; sleep 5
  said 'audio:\|dictation: audio_s' 200
  tail -n +$((B + 1)) "$OUT/notices.log" | grep -c 'microphone not connected' | sed 's/^/"microphone not connected" notices after two dictations: /'
  tail -n +$((B + 1)) "$OUT/notices.log" | grep 'microphone not connected' | cut -c1-330
  quit; echo "afterwards: $(grep -o '"input_device": "[^"]*"' "$D/config.json")"; fi

if want wontopen; then NAME=wontopen; echo "=== a microphone that will not open (CADENT_TEST_MIC_WILL_NOT_OPEN stands in for the refusal)"
  fresh "{ $BASE }"; B=$(cat "$OUT/notices.log" 2>/dev/null | wc -l)
  start env CADENT_TEST_MIC_WILL_NOT_OPEN="Device or resource busy" CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready
  kill -USR1 $C; sleep 1.5; kill -USR2 $C; sleep 0.6; pill wontopen; sleep 4; echo "tray: $(tray Title)"
  echo "dictations recorded: $(said 'dictation: audio_s' | wc -l); notices for it: $(tail -n +$((B + 1)) "$OUT/notices.log" | grep -c 'could not be opened')"
  tail -n +$((B + 1)) "$OUT/notices.log" | grep 'could not be opened' | cut -c1-300; quit
  : > "$D/cadent-rs.log"; start env CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all; ready; hold 1.5; sleep 6
  echo "with the stand-in off: $(said 'dictation: audio_s' 120)"; quit; fi

kill $N $R $X 2>/dev/null
