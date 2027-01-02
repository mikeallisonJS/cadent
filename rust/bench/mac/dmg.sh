#!/bin/sh
# usage: dmg.sh <disk image>   open the disk image without installing anything, and run the app from inside it
# The image is attached read-only at a mount point under CADENT_SCRATCH, hidden from the Finder, and detached at the end.
# The app runs from the image on a scratch data directory, notify-only, with a clip as the microphone, its notices kept
# out of Notification Center, and one dictation through speech and cleanup; nothing is copied to /Applications.
# Needs data-download as download.sh leaves it: the speech model and the smallest cleanup model.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0"); DMG=$1; M=$S/dmg-mount; D=$S/data-dmg; SRC=$S/data-download/models
[ -f "$DMG" ] || { echo "no disk image $DMG" >&2; exit 2; }
LLM=$SRC/llm/Llama-3.2-1B-Instruct-Q4_K_M.gguf
[ -f $LLM ] && [ -d $SRC/transcribe-cpp ] || { echo "run download.sh speech and download.sh cleanup first" >&2; exit 2; }
mkdir -p $M $D/models; ln -sfn $SRC/transcribe-cpp $D/models/transcribe-cpp
hdiutil attach "$DMG" -readonly -nobrowse -noautoopen -mountpoint $M > /dev/null || exit 1
echo "-- in the image: $(ls $M | tr '\n' ';') Applications -> $(readlink $M/Applications)"
APP="$M/Cadent Rust.app"; BIN="$APP/Contents/MacOS/cadent"
codesign --verify --deep --strict "$APP" && echo "-- signature: $(codesign -dv "$APP" 2>&1 | grep -E '^(Identifier|Signature)' | tr '\n' ' ')"
echo "-- version $(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$APP/Contents/Info.plist"); with no CADENT_DATA_DIR its data folder would be: $("$BIN" data-dir)"
printf '{"stt_engine": "parakeet", "stt_model": "parakeet-tdt-0.6b-v2", "hotkey_mode": "hold", "injection_method": "notify-only", "setup_complete": true, "cleanup_mode": true, "llm_model_path": "%s"}\n' $LLM > $D/config.json
: > $D/run.log
PID=$(CADENT_BIN="$BIN" $H/start.sh dmg 03 CADENT_TEST_QUIET_NOTICES=1 CADENT_IDLE_UNLOAD_S=3600)
until grep -q -E "cleanup: ready|cleanup unavailable|did not come up" $D/run.log; do sleep 0.3; done
$H/dictate.sh $PID 1 3 0.3
echo "-- running from the image: $(ps -o comm= -p $PID); children: $(pgrep -P $PID -l | cut -d' ' -f2 | tr '\n' ' ')"
kill -TERM $PID; while kill -0 $PID 2>/dev/null; do sleep 0.1; done; sleep 1
grep -E "data:|tray:|speech: |cleanup: ready|dictation: audio|WARN" $D/run.log | sed -E 's/^[0-9.]+ //; s/ detail=.*//' | cut -c1-230 | sed 's/^/   /'
echo "-- left running from the image: $(pgrep -f "$M/" | wc -l | tr -d ' ')"
hdiutil detach $M > /dev/null && echo "-- detached; mount point empty: $(ls $M | wc -l | tr -d ' ')"
