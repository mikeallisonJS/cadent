#!/bin/sh
# usage: [ONLY="step step"] live.sh   the checks that need an unlocked desktop nobody is using
# Everything goes into a window this script opens, in a scratch app bundle so
# that it has a bundle identifier. Nothing is sent unless that window is in
# front, and the tap is told to count this script's key presses as a person's
# (without that it ignores them, as it should). The clipboard holds a sentinel during each step and is put back to
# what it was found holding after each one; only its kinds of data are printed.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0"); B=${CADENT_BIN_DIR:-$S/target/release}; L=$S/live
IDLE=${IDLE:-120}; ID=com.mikeallisonjs.cadent.livetarget
APP=$L/CadentLiveTarget.app; T=$APP/Contents/MacOS/cadent-live-target
case "$($B/cadent permissions)" in
  *accessibility=missing*) echo "Accessibility is not granted; nothing was done"; exit 1;;
  *screen_locked=true*) echo "the screen is locked; nothing was done"; exit 1;;
esac
[ "$($B/cadent pointer-idle-seconds | cut -d. -f1)" -ge $IDLE ] || { echo "someone moved the pointer in the last $IDLE s; nothing was done"; exit 1; }
[ "$($B/cadent idle-seconds | cut -d. -f1)" -ge 5 ] || { echo "a key was pressed in the last 5 s; nothing was done"; exit 1; }
FOUND=$($B/cadent clipboard types | sed 's/ change_count.*//'); echo "clipboard as found: $FOUND"
case "$FOUND" in
  "types=[]") EMPTY=1;;
  *public.utf8-plain-text*) EMPTY=0
    osascript -e 'clipboard info' | grep -q -E "TIFF|PNGf|JPEG|PDF|furl" && { echo "the clipboard holds something that is not text, which this script could not put back; nothing was done"; exit 1; };;
  *) echo "the clipboard holds no plain text, so this script could not put it back; nothing was done"; exit 1;;
esac
mkdir -p $APP/Contents/MacOS; cp $B/cadent $T
printf '<?xml version="1.0" encoding="UTF-8"?>\n<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>%s</string><key>CFBundleName</key><string>Cadent live target</string><key>CFBundleExecutable</key><string>cadent-live-target</string><key>CFBundlePackageType</key><string>APPL</string></dict></plist>\n' $ID > $APP/Contents/Info.plist
SAVED=$L/clipboard.saved; : > $SAVED; [ $EMPTY = 1 ] || pbpaste > $SAVED
SENTINEL="cadent live test: this was on the clipboard"
put_back() { if [ $EMPTY = 1 ]; then $B/cadent clipboard clear; else pbcopy < $SAVED; fi; }
step() {
  NAME=$1; CONFIG=$2; shift 2
  [ -z "$ONLY" ] || case " $ONLY " in *" $NAME "*) ;; *) return;; esac
  D=$S/data-live-$NAME; mkdir -p $D/models; ln -sfn $S/models/transcribe-cpp $D/models/transcribe-cpp
  printf '%s\n' "$CONFIG" > $D/config.json; : > $D/run.log; : > $L/$NAME.jsonl
  echo "== $NAME"
  if [ "$CLIP" = empty ]; then $B/cadent clipboard clear; else printf %s "$SENTINEL" | pbcopy; fi
  $T text-target $L/$NAME.jsonl 13 $IDLE > $L/$NAME.target 2>&1 &
  sleep 1.5
  grep -q "focused=true" $L/$NAME.target || { echo "the test window did not come to the front ($(cat $L/$NAME.target)); skipped"; wait; put_back; return; }
  TARGET=$(sed -E 's/pid=([0-9]+).*/\1/' $L/$NAME.target); WINDOW=$(sed -E 's/.*window=([0-9]+).*/\1/' $L/$NAME.target)
  env CADENT_DATA_DIR=$D CADENT_FAKE_MIC=$S/audio/03.wav CADENT_ONLY_APP=$ID CADENT_TEST_INJECTED_KEYS=1 CADENT_LOG_TEXT=1 CADENT_IDLE_UNLOAD_S=3600 "$@" $B/cadent >> $D/run.log 2>&1 &
  PID=$!
  until grep -q -E "ready in|did not come up" $D/run.log; do sleep 0.1; done
  sleep 0.3
  $B/cadent press-keys "$COMBO" 1200 $TARGET 2>&1
  sleep 2; screencapture -x -o -l $WINDOW $L/$NAME.png
  sleep 1; kill -TERM $PID; wait
  grep -E "WARN|dictation:" $D/run.log | sed -E 's/^[0-9.]+ //; s/ level=[0-9.]+//'
  echo "the window holds: $(tail -1 $L/$NAME.jsonl | sed -E 's/^\{"t": [0-9.]+, //; s/\}$//')"
  NOW=$(pbpaste)
  if [ "$NOW" = "$SENTINEL" ]; then echo "clipboard after: the sentinel, as before the step"
  elif [ -z "$NOW" ]; then echo "clipboard after: empty"
  else echo "clipboard after: not the sentinel ($($B/cadent clipboard types | sed 's/ change_count.*//'))"; fi
  put_back
}
BASE='"stt_engine": "parakeet", "stt_model": "parakeet-tdt-0.6b-v2", "hotkey_mode": "hold"'
UPPER=$(echo $ID | tr a-z A-Z)
COMBO="<ctrl>+<cmd>"
step paste "{$BASE}"
COMBO="<rctrl>+<rcmd>"; step right-hand "{$BASE}"; COMBO="<ctrl>+<cmd>"
step unicode "{$BASE}" "CADENT_TEST_TEXT=naïve café — ✓ 日本語 😀"
step type "{$BASE, \"injection_method\": \"type\"}" "CADENT_TEST_TEXT=naïve café — ✓ 日本語 😀 and a line long enough to need three events"
step override-type "{$BASE, \"app_overrides\": [{\"process\": \"$UPPER\", \"strategy\": \"type\"}]}"
step override-notify-only "{$BASE, \"app_overrides\": [{\"process\": \"$ID\", \"strategy\": \"notify-only\"}]}"
step override-other-app "{$BASE, \"app_overrides\": [{\"process\": \"com.example.other\", \"strategy\": \"notify-only\"}]}"
step no-restore "{$BASE, \"injection_method\": \"clipboard-no-restore\"}"
CLIP=empty; step empty-clipboard "{$BASE}"; CLIP=
put_back; : > $SAVED
echo "clipboard as left: $($B/cadent clipboard types | sed 's/ change_count.*//')"
