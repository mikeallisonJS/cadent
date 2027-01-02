#!/bin/sh
# usage: guard.sh [runs]   the cleanup floor on a Mac: the sentence of jfk.wav, and one more the same model shortened on beast, through cleanup on Metal with the smallest cleanup model, on scratch data
# The clip itself is not on the Mac, so the sentence both apps hear in it stands in for the transcript (CADENT_TEST_TEXT); cleanup and its guard run as they do after any dictation.
# The macOS twin of bench/win/guard.ps1. Prints what each dictation would have inserted (nothing is inserted anywhere): first with
# the floor as it ships, then after the settings window, opened by the running app and not activated, sets "Cleanup must keep at
# least" to 40% and closes. Nothing is restarted. Needs data-download as download.sh leaves it; nothing is downloaded.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(cd "$(dirname "$0")" && pwd); RUNS=${1:-4}; D=$S/data-guard; SRC=$S/data-download/models
LLM=$SRC/llm/Llama-3.2-1B-Instruct-Q4_K_M.gguf
SAID="And so, my fellow Americans, ask not what your country can do for you, ask what you can do for your country.|Send the contract to Dana, not to the whole team, and ask her to sign it, not just read it."
[ -f $LLM ] || { echo "needs $LLM" >&2; exit 2; }
LLAMA=${CADENT_LLAMA_SERVER:-$(ls -d $S/llama-dl/llama-*/llama-server | tail -1)}
mkdir -p $D/models; ln -sfn $SRC/transcribe-cpp $D/models/transcribe-cpp
printf '{"hotkey_mode": "hold", "stt_model": "parakeet-tdt-0.6b-v2", "llm_model_path": "%s", "cleanup_mode": true, "setup_complete": true, "injection_method": "notify-only"}\n' $LLM > $D/config.json
: > $D/run.log
PID=$(env CADENT_UI_DO="nav,2,;cleanup_min_kept,40," CADENT_UI_NO_ACTIVATE=1 CADENT_UI_NO_MIC=1 CADENT_UI_AT=60,60 CADENT_UI_QUIT_AFTER=4 \
  $H/start.sh guard 03 "CADENT_TEST_TEXT=$SAID" CADENT_LLAMA_SERVER=$LLAMA CADENT_LOG_TEXT=1 CADENT_IDLE_UNLOAD_S=3600)
until grep -q -E "cleanup: ready|cleanup unavailable" $D/run.log; do sleep 0.2; done
said() { sed -n "$1,\$p" $D/run.log | grep -E "set aside|dictation: text|cleanup: .* on " | sed -E 's/^[0-9.]+ [A-Z]+ /   /' | cut -c1-300; }
echo "== with the floor as it ships ($(grep -o '"cleanup_min_kept": [0-9.]*' $D/config.json || echo 'not in config.json: the default'))"
$H/dictate.sh $PID $RUNS 4 0.3; said 1
MARK=$(($(wc -l < $D/run.log) + 1))
kill -XCPU $PID; sleep 7
echo "== after the settings window set it ($(grep -o '"cleanup_min_kept": [0-9.]*' $D/config.json)), in the same run, still pid $PID: $(kill -0 $PID 2>/dev/null && echo running)"
$H/dictate.sh $PID $RUNS 4 0.3; said $MARK
kill -TERM $PID; while kill -0 $PID 2>/dev/null; do sleep 0.1; done
echo "left running: $(ps -axo command | grep -E 'release/cadent|llama-server' | grep "$S" | grep -v grep | wc -l | tr -d ' ')"
