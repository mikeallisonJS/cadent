#!/bin/sh
# usage: mic-arrive.sh   the microphone a person chose in today's Cadent, brought across on a Mac, in scratch
# Two made-up folders (bench/todays_folder.py, today's data directory pointed at scratch first). In the first the microphone is
# the name today's own listing code gives for a device on this Mac (sounddevice.query_devices: it opens no stream); in the second
# it is a device that is not here. Each is brought to a fresh scratch data folder and dictated into twice with the real
# microphone, inserting nowhere. Needs the Microphone grant already given; it stops otherwise, so that it never raises the prompt.
# What the room said is not kept: no text is logged, and the scratch history and logs are emptied.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(cd "$(dirname "$0")" && pwd); REPO=$(cd "$H/../../.." && pwd); B=$S/target/release/cadent
PY=${CADENT_PYTHON:-$S/venv-cadent/bin/python}; SRC=$S/data-download/models
case "$($B permissions)" in *microphone=authorized*) ;; *) echo "the microphone grant is not authorized; nothing was done"; exit 1;; esac
[ -d $SRC/transcribe-cpp ] || { echo "run download.sh speech first" >&2; exit 2; }
fresh() { case "$1" in $S/*) ;; *) echo "not scratch: $1" >&2; exit 2;; esac; [ ! -e "$1" ] || mv "$1" "$S/old-$(basename $1)-$(date +%s)-$$"; }
TODAYS=$($PY -I -c "
import sounddevice as sd
print(sorted({d['name'] for d in sd.query_devices() if d.get('max_input_channels', 0) > 0})[0])")
echo "today's listing code names: [$TODAYS]; this app lists: $($B input-devices | sed 's/^/[/; s/$/]/' | tr '\n' ' ')"
try() {
  NAME=$1; CHOSEN=$2; OLD=$S/todays-folder-mic-$NAME; D=$S/data-mic-$NAME; fresh $OLD; fresh $D
  (cd $REPO && $PY -c "
import platformdirs, runpy, sys
platformdirs.user_data_dir = lambda *a, **k: '$S/todays-data-dir-never-made'
sys.argv = ['todays_folder.py', '$OLD']
runpy.run_path('rust/bench/todays_folder.py', run_name='__main__')" > /dev/null) || exit 1
  $PY -I -c "
import json, sys
p = sys.argv[1] + '/config.json'; c = json.load(open(p))
c['input_device'] = sys.argv[2]; c['cleanup_mode'] = False; c['history_enabled'] = False
json.dump(c, open(p, 'w'), indent=2, ensure_ascii=False)" $OLD "$CHOSEN"
  mkdir -p $D/models; ln -sfn $SRC/transcribe-cpp $D/models/transcribe-cpp; : > $D/run.log
  env CADENT_DATA_DIR=$D CADENT_BRING_OVER_FROM=$OLD CADENT_TEST_SIGNALS=1 CADENT_ONLY_APP=__none__ CADENT_IDLE_UNLOAD_S=3600 \
    CADENT_LAUNCH_AGENTS_DIR=$S/launch-agents-arrive CADENT_UI_NO_ACTIVATE=1 CADENT_UI_QUIT_AFTER=3 $B >> $D/run.log 2>&1 &
  PID=$!
  n=0; until grep -q -E "speech: .* ready in" $D/run.log || [ $n -gt 200 ]; do sleep 0.2; n=$((n+1)); done
  $H/dictate.sh $PID 2 2 1.2
  kill -TERM $PID; while kill -0 $PID 2>/dev/null; do sleep 0.1; done
  echo "== chosen in today's Cadent: [$CHOSEN]"
  echo "   here afterwards: $($PY -I -c "import json,sys; print(repr(json.load(open(sys.argv[1])).get('input_device')))" $D/config.json)"
  grep -E "first start|audio:|microphone|dictation: audio" $D/run.log | sed -E 's/^[0-9.]+ //; s/ outcome=.*//; s/brought from Cadent: [^;]*; //' | cut -c1-330 | sed 's/^/   /'
  : > $D/run.log; : > $D/cadent-rs.log; [ ! -f $D/history.db ] || mv $D/history.db $S/old-history-$NAME-$(date +%s).db
}
try present "$TODAYS"
try away "Made-up Headset"
echo "left running: $(ps -axo command | grep -E 'release/cadent' | grep "$S" | grep -v grep | wc -l | tr -d ' ')"
