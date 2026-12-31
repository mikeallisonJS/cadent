#!/bin/sh
# usage: live-windows.sh   Cadent's three windows opened as a person would get them, on an unlocked desktop nobody is using
# The tray's commands are raised by their stand-in signals; each window comes to the front by itself, is captured from the
# screen, and is sent one key chord a Mac user would try (only while it is in front). Needs data-ui under CADENT_SCRATCH.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0"); B=${CADENT_BIN_DIR:-$S/target/release}; D=$S/data-ui; L=$S/live; IDLE=${IDLE:-120}
case "$($B/cadent permissions)" in *screen_locked=true*|*accessibility=missing*) echo "the screen is locked or Accessibility is missing; nothing was done"; exit 1;; esac
[ "$($B/cadent pointer-idle-seconds | cut -d. -f1)" -ge $IDLE ] || { echo "someone moved the pointer in the last $IDLE s; nothing was done"; exit 1; }
front() { $B/cadent permissions | sed -E 's/.*frontmost=([^ ]+).*/\1/'; }
window_pid() { pgrep -f "cadent-settings.*--linked" | head -1; }
window_id() { ${CADENT_PYTHON:-$S/venv-cadent/bin/python} -c "
import sys, Quartz
for w in Quartz.CGWindowListCopyWindowInfo(Quartz.kCGWindowListOptionOnScreenOnly, 0):
    if w['kCGWindowOwnerPID'] == int(sys.argv[1]) and w['kCGWindowLayer'] == 0 and w['kCGWindowBounds']['Height'] > 100: print(w['kCGWindowNumber']); break" $1; }
BEFORE=$(front); echo "in front before: $BEFORE"
: > $D/run.log
PID=$(env CADENT_UI_QUIT_AFTER=9 $H/start.sh ui 03 CADENT_IDLE_UNLOAD_S=3600)
until grep -q "ready in" $D/run.log; do sleep 0.1; done
try() {
  NAME=$1; SIGNAL=$2; CHORD=$3
  kill -$SIGNAL $PID; sleep 1.8; W=$(window_pid)
  [ -n "$W" ] || { echo "== $NAME: no window"; return; }
  echo "== $NAME: in front: $(front)"
  ID=$(window_id $W); [ -z "$ID" ] || screencapture -x -o -l $ID $L/window-$NAME.png
  if [ -n "$CHORD" ]; then
    $B/cadent press-keys "$CHORD" 60 $W 2>&1 | sed 's/^/   /'; sleep 1
    pgrep -f "cadent-settings.*--linked" >/dev/null && echo "   after $CHORD: the window is still open" || echo "   after $CHORD: the window closed"
  fi
  n=0; while pgrep -f "cadent-settings.*--linked" >/dev/null && [ $n -lt 100 ]; do sleep 0.1; n=$((n+1)); done
  sleep 0.5; echo "   in front after it closed: $(front)"
}
try settings XCPU "<cmd>+w"
try history VTALRM "<cmd>+q"
try wizard PROF ""
kill -TERM $PID; sleep 2
echo "left running: $(ps -axo command | grep -E 'release/cadent' | grep "$S" | grep -v grep | wc -l | tr -d ' ')"
