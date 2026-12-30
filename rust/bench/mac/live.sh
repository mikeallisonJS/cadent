#!/bin/sh
# usage: live.sh   the checks that need an unlocked desktop nobody is using
# Everything goes into a window this script opens. It stops before sending
# anything unless that window is in front, and it puts the clipboard back.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0"); B=$S/target/release; L=$S/live
IDLE=${IDLE:-120}; mkdir -p $L
case "$($B/cadent permissions)" in
  *accessibility=missing*) echo "Accessibility is not granted; nothing was done"; exit 1;;
  *screen_locked=true*) echo "the screen is locked; nothing was done"; exit 1;;
esac
[ "$($B/cadent idle-seconds | cut -d. -f1)" -ge $IDLE ] || { echo "someone used the machine in the last $IDLE s; nothing was done"; exit 1; }
osascript -e 'clipboard info' | grep -q -E "TIFF|PNGf|JPEG|PDF|furl" && { echo "the clipboard holds something that is not text, which this script could not put back; nothing was done"; exit 1; }
SAVED=$L/clipboard.saved; pbpaste > $SAVED; BEFORE=$(shasum < $SAVED)
step() {
  NAME=$1; CONFIG=$2; shift 2
  D=$S/data-live-$NAME; mkdir -p $D/models; ln -sfn $S/models/transcribe-cpp $D/models/transcribe-cpp
  printf '%s\n' "$CONFIG" > $D/config.json; : > $D/run.log; : > $L/$NAME.jsonl
  $B/cadent text-target $L/$NAME.jsonl 14 $IDLE > $L/$NAME.target 2>&1 &
  sleep 1.5
  grep -q "focused=true" $L/$NAME.target || { echo "== $NAME: the test window did not come to the front; skipped"; wait; return; }
  TARGET=$(sed -E 's/pid=([0-9]+).*/\1/' $L/$NAME.target)
  env CADENT_DATA_DIR=$D CADENT_FAKE_MIC=$S/audio/03.wav CADENT_ONLY_APP=cadent CADENT_TEST_INJECTED_KEYS=1 CADENT_LOG_TEXT=1 "$@" $B/cadent >> $D/run.log 2>&1 &
  PID=$!
  until grep -q -E "ready in|did not come up" $D/run.log; do sleep 0.1; done
  $B/cadent press-keys "${COMBO:-<ctrl>+<cmd>}" 1200 $TARGET
  sleep 4; kill -TERM $PID; wait
  echo "== $NAME"
  grep -E "WARN|dictation:" $D/run.log | sed -E 's/^[0-9.]+ //; s/ level=[0-9.]+//'
  tail -1 $L/$NAME.jsonl
  [ "$(pbpaste | shasum)" = "$BEFORE" ] && echo "clipboard unchanged" || echo "CLIPBOARD CHANGED"
}
BASE='"stt_engine": "parakeet", "stt_model": "parakeet-tdt-0.6b-v2", "hotkey_mode": "hold"'
step paste "{$BASE}"
COMBO="<rctrl>+<rcmd>" step right-hand "{$BASE}"
step unicode "{$BASE}" "CADENT_TEST_TEXT=naïve café — ✓ 日本語 😀"
step type "{$BASE, \"injection_method\": \"type\"}" "CADENT_TEST_TEXT=naïve café — ✓ 日本語 😀 and a line long enough to need three events"
step override-type "{$BASE, \"app_overrides\": [{\"process\": \"CADENT\", \"strategy\": \"type\"}]}"
step notify-only "{$BASE, \"app_overrides\": [{\"process\": \"cadent\", \"strategy\": \"notify-only\"}]}"
step no-restore "{$BASE, \"injection_method\": \"clipboard-no-restore\"}"
pbcopy < $SAVED
[ "$(pbpaste | shasum)" = "$BEFORE" ] && echo "clipboard as it was found" || echo "CLIPBOARD NOT RESTORED"
: > $SAVED
