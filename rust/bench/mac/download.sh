#!/bin/sh
# usage: download.sh speech|cleanup|unknown   a missing model on a Mac, from Hugging Face into a scratch data directory
# speech and cleanup: the download starts by itself, is cancelled part way (the tray's Cancel download, by its stand-in
# signal), the app is stopped and started again, the download carries on from the part file, the file is checked and
# loaded, and one clip is dictated (notify-only). unknown: a cleanup file no catalogue row names.
# The downloaded files stay under CADENT_SCRATCH/data-download until that directory is deleted.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0"); D=$S/data-download; WHAT=${1:-speech}
LLAMA=${CADENT_LLAMA_SERVER:-$(ls -d $S/llama-dl/llama-*/llama-server | tail -1)}
mkdir -p $D/models
BASE='"stt_engine": "parakeet", "stt_model": "parakeet-tdt-0.6b-v2", "hotkey_mode": "hold", "injection_method": "notify-only", "setup_complete": true'
case $WHAT in
  speech) printf '{%s}\n' "$BASE" > $D/config.json; FILE=$D/models/transcribe-cpp/parakeet-tdt-0.6b-v2-Q4_K_M.gguf; READY="speech: .* ready in";;
  cleanup) FILE=$D/models/llm/Llama-3.2-1B-Instruct-Q4_K_M.gguf; READY="cleanup: ready"
    printf '{%s, "cleanup_mode": true, "llm_model_path": "%s"}\n' "$BASE" "$FILE" > $D/config.json;;
  unknown) FILE=$D/models/llm/no-such-model.gguf; printf '{%s, "cleanup_mode": true, "llm_model_path": "%s"}\n' "$BASE" "$FILE" > $D/config.json;;
esac
lines() { grep -E "download|cleanup:|speech:|toast|WARN" $D/run.log | grep -v "dictation:" | sed -E 's/^[0-9.]+ //' | cut -c1-260 | sed 's/^/   /'; }
: > $D/run.log
PID=$($H/start.sh download 03 CADENT_LLAMA_SERVER=$LLAMA CADENT_IDLE_UNLOAD_S=3600)
if [ $WHAT = unknown ]; then sleep 8; kill -TERM $PID; while kill -0 $PID 2>/dev/null; do sleep 0.1; done; lines; exit 0; fi
until [ "$(stat -f %z $FILE.part 2>/dev/null || echo 0)" -ge 30000000 ]; do sleep 0.2; done
kill -XFSZ $PID; sleep 2
echo "-- cancelled: part file $(stat -f %z $FILE.part) bytes; download children left: $(pgrep -f 'cadent-speech fetch' | wc -l | tr -d ' ')"
kill -TERM $PID; while kill -0 $PID 2>/dev/null; do sleep 0.1; done
lines; : > $D/run.log
T0=$(date +%s); PART=$(stat -f %z $FILE.part)
PID=$($H/start.sh download 03 CADENT_LLAMA_SERVER=$LLAMA CADENT_IDLE_UNLOAD_S=3600)
until grep -q -E "$READY|did not come up|failed" $D/run.log; do sleep 0.5; done; sleep 1
echo "-- started again with $PART bytes in the part file; ready $(( $(date +%s) - T0 )) s later; file $(stat -f %z $FILE) bytes, sha256 $(shasum -a 256 $FILE | cut -c1-64); part file left: $(ls $FILE.part 2>/dev/null | wc -l | tr -d ' ')"
$H/dictate.sh $PID 1 3 0.3
kill -TERM $PID; while kill -0 $PID 2>/dev/null; do sleep 0.1; done
lines; grep "dictation: audio" $D/run.log | sed -E 's/^[0-9.]+ //; s/ detail=.*//' | sed 's/^/   /'
