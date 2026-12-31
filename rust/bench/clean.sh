#!/bin/sh
# usage (inside nest.sh x11-run.sh): clean.sh auto|cpu
# cleanup through the worker: load time, release to cleaned text for 15 transcripts of three lengths,
# memory with both workers loaded and after cleanup is switched off. The Linux twin of bench/win/clean.ps1.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; D=$S/d/clean; c=$S/bin/cadent; R=${1:-auto}; LOG=$S/clean-$R.log; here=$(dirname "$0")
sed -i "s/\"stt_device\": \"[a-z]*\"/\"stt_device\": \"$R\"/; s/\"llm_runtime\": \"[a-z]*\"/\"llm_runtime\": \"$R\"/; s/\"cleanup_mode\": [a-z]*/\"cleanup_mode\": true/; s/\"paused\": [a-z]*/\"paused\": false/" $D/config.json
TEXTS=$(grep -v '^\s*$' ${TEXTS_FILE:-$here/win/texts.txt} | paste -sd'|')
CADENT_DATA_DIR=$D CADENT_TEST_SIGNALS=1 CADENT_ONLY_APP=__none__ CADENT_LOG_TEXT=1 CADENT_NO_TOASTS=1 CADENT_LLAMA_SERVER=$S/llama-server/llama-server \
  CADENT_TEST_TEXT="$TEXTS" CADENT_IDLE_UNLOAD_S=3600 CADENT_FAKE_MIC=$S/clips/c03.wav $c >$LOG 2>&1 &
C=$!
count() { grep -c "$1" $LOG; }
until_count() { n=0; while [ "$(count "$1")" -lt "$2" ] && [ $n -lt ${3:-600} ]; do sleep 0.2; n=$((n+1)); done; }
gpu() { for p in $(pgrep -P $C) ; do nvidia-smi --query-compute-apps=pid,used_memory --format=csv,noheader 2>/dev/null | grep "^$p," | sed "s/^/   gpu memory: $(cat /proc/$p/comm) /"; done; }
dictate() { before=$(count 'dictation: audio'); $c signal $C down; sleep 0.3; $c signal $C up; until_count 'dictation: audio' $((before+1)) 900; }
until_count 'cleanup: ready' 1; until_count 'speech: .* ready in' 1; sleep 1
echo "-- both workers loaded"; $here/mem.sh $C; gpu
for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16; do dictate; sleep 2; done
echo "-- after 16 dictations"; $here/mem.sh $C; gpu
$c signal $C cleanup; sleep 2
echo "-- cleanup switched off"; $here/mem.sh $C; gpu
$c signal $C cleanup; until_count 'cleanup: ready' 2; sleep 1
dictate; sleep 1
$c signal $C pause; sleep 2
echo "-- paused (cleanup still on in config.json)"; $here/mem.sh $C
$c signal $C pause; sleep 1
$c signal $C quit; sleep 3
grep 'cleanup: ' $LOG | sed 's/^[0-9.]* [A-Z]* /   /' | cut -c1-200
grep -o 'engine_ms=[0-9]* cleanup_ms=[0-9-]* release_to_text_ms=[0-9]*' $LOG | tr -d 'a-z_=' > $S/clean-$R.rows
awk 'NR==1{printf "   first dictation after the load: cleanup %s ms, release to text %s ms\n",$2,$3} NR==17{printf "   first dictation after the reload: cleanup %s ms, release to text %s ms\n",$2,$3}' $S/clean-$R.rows
for k in 0 1 2; do
  awk -v k=$k 'NR>=2 && NR<=16 && int(((NR-1)%15)/5)==k {print $2, $3, $1}' $S/clean-$R.rows | sort -n | awk -v k=$k 'BEGIN{split("short medium long",n," ")} {c[NR]=$1} END{printf "   %s: cleanup median %d ms (%d to %d), n=%d", n[k+1], c[int((NR+1)/2)], c[1], c[NR], NR}'
  awk -v k=$k 'NR>=2 && NR<=16 && int(((NR-1)%15)/5)==k {print $3}' $S/clean-$R.rows | sort -n | awk '{t[NR]=$1} END{printf "; release to cleaned text median %d ms\n", t[int((NR+1)/2)]}'
done
grep -o 'dictation: text=".*"$' $LOG | sed 's/^dictation: text="//; s/"$//' > $S/clean-$R-texts.txt
echo "   e.g. $(sed -n 2p $S/clean-$R-texts.txt) | $(sed -n 7p $S/clean-$R-texts.txt | cut -c1-110)"
echo "   notes in the log: $(grep -c 'deadline\|timed out\|raw' $LOG) lines about deadlines; left running: $(pgrep -x 'cadent|cadent-speech|llama-server' | wc -l)"
