#!/bin/sh
# usage: arrive.sh   the first start bringing settings, words and history from a made-up Cadent folder, end to end, in scratch
# The macOS twin of bench/win/arrive.ps1. The folder to bring from is made by today's storage code (bench/todays_folder.py) with
# today's data directory pointed at scratch first, so today's real folder is never named, read or looked for; the app is started
# on a scratch data directory, where it looks for nothing of today's unless CADENT_BRING_OVER_FROM names a folder. A bare
# executable has no Notification Center, so the notices are read from the log. Nothing is inserted anywhere (CADENT_ONLY_APP).
# Needs data-download as download.sh leaves it: the speech model and the 808 MB cleanup model. Nothing is downloaded.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(cd "$(dirname "$0")" && pwd); REPO=$(cd "$H/../../.." && pwd); B=$S/target/release/cadent
PY=${CADENT_PYTHON:-$S/venv-cadent/bin/python}; LLAMA=${CADENT_LLAMA_SERVER:-$(ls -d $S/llama-dl/llama-*/llama-server | tail -1)}
SRC=$S/data-download/models; LLM=Llama-3.2-1B-Instruct-Q4_K_M.gguf; A=$S/launch-agents-arrive
[ -f $SRC/llm/$LLM ] && [ -d $SRC/transcribe-cpp ] || { echo "run download.sh speech and download.sh cleanup first" >&2; exit 2; }
fresh() { case "$1" in $S/*) ;; *) echo "not scratch: $1" >&2; exit 2;; esac; [ ! -e "$1" ] || mv "$1" "$S/old-$(basename $1)-$(date +%s)-$$"; }
hashed() { (cd "$1" && find . -type f | sort | while read f; do shasum -a 256 "$f"; done) | shasum -a 256 | cut -c1-64; }
said() { grep -E "$2" $S/$1/run.log | sed -E 's/^[0-9.]+ //' | cut -c1-${3:-330} | sed 's/^/   /'; }
start() { D=$S/$1; shift; : > $D/run.log
  env CADENT_DATA_DIR=$D CADENT_TEST_SIGNALS=1 CADENT_ONLY_APP=__none__ CADENT_LOG_TEXT=1 CADENT_UI_NO_ACTIVATE=1 CADENT_UI_NO_MIC=1 CADENT_UI_AT=60,60 \
    CADENT_UI_QUIT_AFTER=4 CADENT_LLAMA_SERVER=$LLAMA CADENT_IDLE_UNLOAD_S=3600 CADENT_LAUNCH_AGENTS_DIR=$A CADENT_FAKE_MIC=$S/audio/03.wav "$@" $B >> $D/run.log 2>&1 &
  PID=$!; }
stop() { kill -TERM $PID; while kill -0 $PID 2>/dev/null; do sleep 0.1; done; }
field() { $PY -I -c "import json,sys; c=json.load(open(sys.argv[1])); print(' '.join(f'{k}={c.get(k)!r}' for k in sys.argv[2:]))" "$@"; }
with_models() { mkdir -p $1/models; ln -sfn $SRC/transcribe-cpp $1/models/transcribe-cpp; ln -sfn $SRC/llm $1/models/llm; }

OLD=$S/todays-folder-arrive; fresh $OLD; mkdir -p $A
(cd $REPO && $PY -c "
import platformdirs, runpy, sys
platformdirs.user_data_dir = lambda *a, **k: '$S/todays-data-dir-never-made'
sys.argv = ['todays_folder.py', '$OLD']
runpy.run_path('rust/bench/todays_folder.py', run_name='__main__')" > /dev/null) || exit 1
$PY -I -c "
import json, sys
p = sys.argv[1] + '/config.json'; c = json.load(open(p))
c['hotkey'] = '<ctrl>+<alt>+6'; c['llm_model_path'] = sys.argv[1] + '/models/llm/$LLM'; c['paused'] = True
json.dump(c, open(p, 'w'), indent=2)" $OLD
BEFORE=$(hashed $OLD)
echo "== the made-up folder: $(field $OLD/config.json hotkey stt_engine stt_model stt_device llm_runtime cleanup_mode autostart paused setup_complete)"

echo "== a first start, with a folder of Cadent's to bring from"
fresh $S/data-arrive; with_models $S/data-arrive
start data-arrive CADENT_BRING_OVER_FROM=$OLD
n=0; until grep -q -E "cleanup: ready|cleanup unavailable" $D/run.log || [ $n -gt 300 ]; do sleep 0.2; n=$((n+1)); done
kill -USR1 $PID; sleep 0.4; kill -USR2 $PID; sleep 4
said data-arrive "first start|notice|window: |permission|speech: .* on |cleanup: ready|dictation: "
stop
echo "   files here now: $(ls $D | tr '\n' ' ')"
echo "   $(field $D/config.json hotkey stt_engine stt_model stt_device llm_runtime cleanup_mode setup_complete autostart paused)"
echo "   llm_model_path inside this folder: $(field $D/config.json llm_model_path | grep -c "$D/models/llm/$LLM"); app overrides: $($PY -I -c "import json,sys; print(len(json.load(open(sys.argv[1]))['app_overrides']))" $D/config.json)"
echo "   the marker: $(tr -d '\n' < $D/brought-over.json | sed -E 's/  +/ /g; s/.*"brought"/"brought"/' | cut -c1-600)"
echo "   history rows: $(sqlite3 $D/history.db 'select count(*) from dictations'); vocabulary terms: $($PY -I -c "import json,sys; print(len(json.load(open(sys.argv[1]))['terms']))" $D/vocabulary.json); wizard windows opened: $(grep -c 'window: wizard' $D/run.log)"
echo "   start at login: files in the scratch agents folder: $(ls $A | wc -l | tr -d ' '); files named cadent-rs in ~/Library/LaunchAgents: $(ls $HOME/Library/LaunchAgents 2>/dev/null | grep -c 'cadent-rs')"

echo "== a second start of the same folder, with one setting changed by hand in between"
$PY -I -c "
import json, sys
c = json.load(open(sys.argv[1])); c['hotkey'] = '<ctrl>+<alt>+f8'; json.dump(c, open(sys.argv[1], 'w'), indent=2)" $D/config.json
start data-arrive CADENT_BRING_OVER_FROM=$OLD; sleep 5; stop
echo "   'first start' lines in its log: $(grep -c 'first start' $D/run.log); $(field $D/config.json hotkey)"

echo "== a first start on an empty scratch folder with no folder named to bring from"
fresh $S/data-arrive-none; mkdir -p $S/data-arrive-none
start data-arrive-none; sleep 5; stop
echo "   'first start' lines: $(grep -c 'first start' $D/run.log); marker written: $(ls $D/brought-over.json 2>/dev/null | wc -l | tr -d ' ')"; said data-arrive-none "window: "

echo "== a first start that brings settings, on a Mac that has not granted Accessibility (stood in: CADENT_TEST_NO_ACCESSIBILITY)"
fresh $S/data-arrive-nogrant; with_models $S/data-arrive-nogrant
start data-arrive-nogrant CADENT_BRING_OVER_FROM=$OLD CADENT_TEST_NO_ACCESSIBILITY=1
n=0; until grep -q -E "speech: .* ready in" $D/run.log || [ $n -gt 200 ]; do sleep 0.2; n=$((n+1)); done; sleep 2
said data-arrive-nogrant "first start|notice|window: |permission|hotkey|tray" 400
stop

echo "== a dictation on a Mac that has not let Cadent use the microphone (stood in: a recording of zeros)"
$PY -I -c "
import sys, wave
w = wave.open(sys.argv[1], 'wb'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(16000); w.writeframes(bytes(2 * 16000 * 2)); w.close()" $S/audio/zeros.wav
start data-arrive CADENT_FAKE_MIC=$S/audio/zeros.wav
n=0; until grep -q -E "speech: .* ready in" $D/run.log || [ $n -gt 200 ]; do sleep 0.2; n=$((n+1)); done
kill -USR1 $PID; sleep 1; kill -USR2 $PID; sleep 2
said data-arrive "audio:|notice|dictation: "
stop

echo "== Cadent's made-up folder afterwards: $([ "$(hashed $OLD)" = "$BEFORE" ] && echo 'every file hashes as before' || echo CHANGED) ($(find $OLD -type f | wc -l | tr -d ' ') files)"
echo "left running: $(ps -axo command | grep -E 'release/cadent|llama-server' | grep "$S" | grep -v grep | wc -l | tr -d ' ')"
