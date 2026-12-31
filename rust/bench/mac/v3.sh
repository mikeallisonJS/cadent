#!/bin/sh
# usage: v3.sh   Parakeet v3, the multilingual row, on a Mac: its download, its load on Metal, an English clip seven times,
# and a German and a French sentence that the system's own voices speak into a file. Nothing is played through the speakers.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0"); D=$S/data-v3; mkdir -p $D/models
printf '{"stt_engine": "parakeet", "stt_model": "parakeet-tdt-0.6b-v3", "hotkey_mode": "hold", "injection_method": "notify-only", "setup_complete": true}\n' > $D/config.json
speak() { say -v "$1" -o $S/audio/$2.aiff "$3" && afconvert -f WAVE -d LEI16@16000 -c 1 $S/audio/$2.aiff $S/audio/$2.wav; }
speak Anna v3-de "Guten Morgen. Ich möchte heute Nachmittag einen Termin beim Zahnarzt vereinbaren."
speak "Eddy (French (France))" v3-fr "Bonjour. Je voudrais réserver une table pour quatre personnes ce soir."
run() {
  : > $D/run.log
  PID=$($H/start.sh v3 $1 CADENT_IDLE_UNLOAD_S=3600 CADENT_LOG_TEXT=1)
  until grep -q -E "ready in|did not come up|failed to load" $D/run.log; do sleep 0.5; done; sleep 0.5
  $H/dictate.sh $PID $2 1.5 0.3
  kill -TERM $PID; while kill -0 $PID 2>/dev/null; do sleep 0.1; done
  grep -E "download: |speech: |WARN" $D/run.log | sed -E 's/^[0-9.]+ //' | cut -c1-200 | sed 's/^/   /'
}
echo "-- English clip 03, 7 times"; run 03 7
grep "dictation: audio" $D/run.log | sed -E 's/.*release_to_text_ms=([0-9]+).*/\1/' | sort -n | tr '\n' ' ' | awk '{print "   release to text, ms, sorted: " $0 " median " $4}'
grep -m1 "text=" $D/run.log | sed -E 's/^[0-9.]+ [A-Z]+ /   /' | cut -c1-200
for L in de fr; do echo "-- $L"; run v3-$L 1; grep -E "dictation: audio|text=" $D/run.log | sed -E 's/^[0-9.]+ [A-Z]+ /   /; s/ detail=.*//' | cut -c1-220; done
: > $D/run.log; : > $D/cadent-rs.log
