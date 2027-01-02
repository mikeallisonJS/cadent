#!/bin/sh
# usage: mic-refused.sh   a microphone that will not open, on a Mac: what the app says, and that the next dictation works
# CADENT_TEST_MIC_WILL_NOT_OPEN stands in for the refusal, with its value as the system's reason. Scratch data, notify-only,
# a clip as the microphone for the run without the stand-in. Two dictations with it, then one without in a new start.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0"); D=$S/data-auto
said() { grep -E "notice|audio:|pill|dictation: audio" $D/run.log | sed -E 's/^[0-9.]+ //; s/ detail=.*//' | cut -c1-300 | sed 's/^/   /'; }
run() { : > $D/run.log; PID=$($H/start.sh auto 03 CADENT_IDLE_UNLOAD_S=3600 CADENT_LOG_PILL=1 "$@")
  until grep -q -E "ready in|did not come up" $D/run.log; do sleep 0.1; done; $H/dictate.sh $PID $N 2 0.5
  kill -TERM $PID; while kill -0 $PID 2>/dev/null; do sleep 0.1; done; said; }
echo "== the microphone will not open, two dictations"; N=2; run "CADENT_TEST_MIC_WILL_NOT_OPEN=the device is in use by another program"
echo "   notices that say it could not be opened: $(grep -c 'could not be opened' $D/run.log); that say nothing was heard: $(grep -c 'Nothing was heard' $D/run.log); that name Windows: $(grep -c 'Windows' $D/run.log)"
echo "== the stand-in off, a new start, one dictation"; N=1; run
echo "left running: $(ps -axo command | grep -E 'release/cadent' | grep "$S" | grep -v grep | wc -l | tr -d ' ')"
