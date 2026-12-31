#!/bin/sh
# usage: live-record.sh   a chord recorded in the settings window and listened for without a restart, on an unlocked desktop nobody is using
# The settings window is opened by the tray's stand-in signal and starts its own hotkey recorder (CADENT_UI_DO). The test driver
# posts Ctrl+Option only while that window is in front; the keys reach the window through the resident process's real event tap.
# Then the new chord is held: the same process must start a dictation on it. Notify-only, a clip as the microphone, scratch data.
# Written while the Mac's screen was locked. It refuses to run there, so it has not run.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0"); B=${CADENT_BIN_DIR:-$S/target/release}; D=$S/data-record; IDLE=${IDLE:-120}
case "$($B/cadent permissions)" in *screen_locked=true*|*accessibility=missing*) echo "the screen is locked or Accessibility is missing; nothing was done"; exit 1;; esac
[ "$($B/cadent pointer-idle-seconds | cut -d. -f1)" -ge $IDLE ] || { echo "someone moved the pointer in the last $IDLE s; nothing was done"; exit 1; }
front() { $B/cadent permissions | sed -E 's/.*frontmost=([^ ]+).*/\1/'; }
mkdir -p $D/models; ln -sfn $S/models/transcribe-cpp $D/models/transcribe-cpp
printf '{"stt_engine": "parakeet", "stt_model": "parakeet-tdt-0.6b-v2", "hotkey": "<ctrl>+<cmd>", "hotkey_mode": "hold", "injection_method": "notify-only", "setup_complete": true}\n' > $D/config.json
: > $D/run.log
echo "in front before: $(front)"
PID=$(env CADENT_UI_QUIT_AFTER=14 "CADENT_UI_DO=nav,1,;hotkey,0," $H/start.sh record 03 CADENT_TEST_INJECTED_KEYS=1 CADENT_IDLE_UNLOAD_S=3600)
until grep -q -E "ready in|did not come up" $D/run.log; do sleep 0.1; done
kill -XCPU $PID; sleep 2; W=$(pgrep -f "cadent-settings.*--linked" | head -1)
[ -n "$W" ] || { echo "no settings window; nothing was sent"; kill -TERM $PID; exit 1; }
echo "the settings window is pid $W; in front: $(front)"
$B/cadent press-keys "<ctrl>+<alt>" 700 $W 2>&1 | sed 's/^/   /'; sleep 1.5
echo "config.json: $(grep -o '"hotkey": "[^"]*"' $D/config.json)"
$B/cadent press-keys "<ctrl>+<alt>" 3200 $W 2>&1 | sed 's/^/   /'; sleep 2
grep -E "hotkey:|dictation: audio" $D/run.log | sed -E 's/^[0-9.]+ //; s/ detail=.*//' | cut -c1-200 | sed 's/^/   /'
kill -0 $PID 2>/dev/null && echo "the resident process is still pid $PID: nothing was restarted"
kill -TERM $PID; sleep 2
echo "in front after: $(front); left running: $(ps -axo command | grep -E 'release/cadent' | grep "$S" | grep -v grep | wc -l | tr -d ' ')"
