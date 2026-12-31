#!/bin/sh
# usage: live-mic.sh [clip]   one real dictation: the microphone, the real tap, the pill's meter, a paste into the test's own window
# Needs the Microphone grant already given; it stops if the grant is not "authorized", so that it never raises the prompt.
# With a clip, the clip is played through the Mac's speakers at a third of the current volume while the chord is held,
# so that there is speech to hear with nobody at the machine. The volume setting itself is not touched.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; B=${CADENT_BIN_DIR:-$S/target/release}; L=$S/live; CLIP=$1
IDLE=${IDLE:-120}; ID=com.mikeallisonjs.cadent.livetarget; T=$L/CadentLiveTarget.app/Contents/MacOS/cadent-live-target
STATE=$($B/cadent permissions)
case "$STATE" in *microphone=authorized*) ;; *) echo "the microphone grant is not authorized ($(echo "$STATE" | sed -E 's/.*(microphone=[^ ]+).*/\1/')); nothing was done"; exit 1;; esac
case "$STATE" in *accessibility=missing*|*screen_locked=true*) echo "no Accessibility grant, or the screen is locked; nothing was done"; exit 1;; esac
[ "$($B/cadent pointer-idle-seconds | cut -d. -f1)" -ge $IDLE ] || { echo "someone moved the pointer in the last $IDLE s; nothing was done"; exit 1; }
[ -x "$T" ] || { echo "run live.sh once first: it makes the test window's bundle"; exit 1; }
cp $B/cadent $T
SAVED=$L/clipboard.saved; $B/cadent clipboard save $SAVED || exit 1
SENTINEL="cadent live test: this was on the clipboard"; printf %s "$SENTINEL" | pbcopy
D=$S/data-live-mic; mkdir -p $D/models; ln -sfn $S/models/transcribe-cpp $D/models/transcribe-cpp
printf '{"stt_engine": "parakeet", "stt_model": "parakeet-tdt-0.6b-v2", "hotkey_mode": "hold", "setup_complete": true}\n' > $D/config.json; : > $D/run.log; : > $L/mic.jsonl
$T text-target $L/mic.jsonl 16 $IDLE > $L/mic.target 2>&1 &
sleep 1.5
grep -q "focused=true" $L/mic.target || { echo "the test window did not come to the front; nothing was sent"; wait; $B/cadent clipboard restore $SAVED >/dev/null; exit 1; }
TARGET=$(sed -E 's/pid=([0-9]+).*/\1/' $L/mic.target)
env CADENT_DATA_DIR=$D CADENT_ONLY_APP=$ID CADENT_TEST_INJECTED_KEYS=1 CADENT_LOG_TEXT=1 CADENT_IDLE_UNLOAD_S=3600 CADENT_LAUNCH_AGENTS_DIR=$S/launch-agents $B/cadent >> $D/run.log 2>&1 &
PID=$!
until grep -q -E "ready in|did not come up" $D/run.log; do sleep 0.1; done; sleep 0.3
[ -z "$CLIP" ] || (sleep 0.6; afplay -v 0.33 "$CLIP") &
(sleep 2.2; screencapture -x -R 648,752,220,80 $L/mic-pill-recording.png) &
$B/cadent press-keys "<ctrl>+<cmd>" 4200 $TARGET 2>&1
sleep 2.5; kill -TERM $PID; wait
grep -E "WARN|dictation:" $D/run.log | sed -E 's/^[0-9.]+ //; s/level=/level=/' | cut -c1-220
echo "the window holds: $(tail -1 $L/mic.jsonl | sed -E 's/^\{"t": [0-9.]+, //; s/\}$//')"
[ "$(pbpaste)" = "$SENTINEL" ] && echo "clipboard after: the sentinel, as before" || echo "clipboard after: not the sentinel"
$B/cadent clipboard restore $SAVED > /dev/null; : > $SAVED
echo "clipboard as left: $($B/cadent clipboard types | sed 's/ change_count.*//')"
: > $D/run.log; : > $D/cadent-rs.log
