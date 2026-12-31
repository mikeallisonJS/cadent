#!/bin/sh
# usage: clean.sh clean|clean-cpu   cleanup through the worker: load, release to cleaned text for 15 transcripts of three lengths, memory with both workers loaded and after cleanup is switched off
# The macOS twin of bench/win/clean.ps1. Needs data-<name> with cleanup on, and llama-server under CADENT_SCRATCH/llama-dl.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0"); NAME=${1:-clean}; D=$S/data-$NAME
LLAMA=${CADENT_LLAMA_SERVER:-$(ls -d $S/llama-dl/llama-*/llama-server | tail -1)}
TEXTS=$(grep -v '^ *$' $H/../win/texts.txt | tr '\n' '|' | sed 's/|$//')
GAP=1.8; [ "$NAME" = clean-cpu ] && GAP=9
ready() { until [ "$(grep -c 'cleanup: ready' $D/run.log)" -ge $1 ]; do sleep 0.2; done; }
: > $D/run.log
PID=$($H/start.sh $NAME 03 CADENT_LLAMA_SERVER=$LLAMA CADENT_LOG_TEXT=1 CADENT_IDLE_UNLOAD_S=3600 "CADENT_TEST_TEXT=$TEXTS")
ready 1; sleep 1
echo "-- both workers loaded: $($H/gpu.sh)"; python3 -I $H/mem.py $PID
$H/dictate.sh $PID 16 $GAP 0.3
echo "-- after 16 dictations: $($H/gpu.sh)"; python3 -I $H/mem.py $PID
kill -WINCH $PID; sleep 2
echo "-- cleanup switched off: $($H/gpu.sh)"; python3 -I $H/mem.py $PID
kill -WINCH $PID; ready 2; sleep 1
$H/dictate.sh $PID 1 $GAP 0.3; sleep 2
kill -URG $PID; sleep 2
echo "-- paused (cleanup still on in config.json): $($H/gpu.sh)"; python3 -I $H/mem.py $PID
kill -URG $PID; sleep 1
kill -TERM $PID; sleep 3
grep 'cleanup: ' $D/run.log | sed -E 's/^[0-9.]+ [A-Z]+ /   /'
grep 'dictation: audio' $D/run.log | sed -E 's/.*engine_ms=([0-9]+) cleanup_ms=([0-9]+) release_to_text_ms=([0-9]+).*chars=([0-9]+).*/\1 \2 \3 \4/' > $D/rows.txt
awk 'NR==1{printf "   first dictation after the load: cleanup %d ms, release to text %d ms\n",$2,$3} NR==17{printf "   first dictation after the reload: cleanup %d ms, release to text %d ms\n",$2,$3}' $D/rows.txt
for k in 0 1 2; do
  awk -v k=$k 'NR>=2 && NR<=16 && int(((NR-1)%15)/5)==k {print $2, $3}' $D/rows.txt | sort -n > $D/set.txt
  NAMEK=$(echo "short medium long" | cut -d' ' -f$((k+1)))
  echo "   $NAMEK: cleanup median $(sort -n -k1 $D/set.txt | sed -n 3p | cut -d' ' -f1) ms ($(sort -n -k1 $D/set.txt | head -1 | cut -d' ' -f1) to $(sort -n -k1 $D/set.txt | tail -1 | cut -d' ' -f1)); release to cleaned text median $(sort -n -k2 $D/set.txt | sed -n 3p | cut -d' ' -f2) ms"
done
grep 'dictation: text=' $D/run.log | sed -E 's/.*text="(.*)"$/\1/' > $D/cleaned-texts.txt
echo "   e.g. $(sed -n 2p $D/cleaned-texts.txt) | $(sed -n 7p $D/cleaned-texts.txt | cut -c1-110)"
echo "   left running: $(ps -axo command | grep -E 'llama-server --model|hold-leash|cadent-speech --worker|release/cadent$' | grep "$S" | grep -v grep | wc -l | tr -d ' ')"
