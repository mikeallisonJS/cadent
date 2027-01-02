#!/bin/sh
# usage: bar3.sh   launch to ready, and memory with the model loaded, idle, and unloaded
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0")
now() { perl -MTime::HiRes=time -e 'printf "%.3f\n", time'; }
ready() {
  D=$S/data-$1; : > $D/run.log; T0=$(now); shift
  PID=$($H/start.sh "$@")
  until grep -q -E "speech: .* ready in|did not come up" $D/run.log; do sleep 0.05; done
  grep "speech:" $D/run.log | tail -1 | awk -v t0=$T0 '{printf "  launch_to_ready=%.2f s  ", $1-t0}'
  grep "speech:" $D/run.log | tail -1 | sed -E 's/^[0-9.]+ INFO speech: [^ ]+ //'
}
FIRST=$S/target/release/cadent-speech-first-$(date +%s)
cp $S/target/release/cadent-speech $FIRST
echo "== first run, under a worker name macOS has not seen"
ready auto auto 05 CADENT_SPEECH_WORKER=$FIRST; kill -TERM $PID; sleep 2
echo "== the same name again"
ready auto auto 05 CADENT_SPEECH_WORKER=$FIRST; kill -TERM $PID; sleep 2
mv "$FIRST" "$S/logs/worker-copy-used-for-first-run"
for dev in auto cpu; do
  echo "== later runs, $dev"
  for run in 1 2 3; do ready $dev $dev 05; kill -TERM $PID; sleep 2; done
done
for dev in auto cpu; do
  echo "== memory, $dev: before launch $($H/gpu.sh)"
  ready $dev $dev 05 CADENT_IDLE_UNLOAD_S=3600
  sleep 2; echo "-- just loaded: $($H/gpu.sh)"; python3 -I $H/mem.py $PID
  $H/dictate.sh $PID 20 1 0.2; sleep 2
  echo "-- after 20 dictations of the 10.2 s clip: $($H/gpu.sh)"; python3 -I $H/mem.py $PID
  for minute in 1 2 3 4 5; do sleep 60; echo "-- idle for $minute min: $($H/gpu.sh)"; python3 -I $H/mem.py $PID | tail -3; done
  python3 -I $H/mem.py $PID 3 10 | tail -1
  $H/dictate.sh $PID 1 3 0.4
  echo "-- first dictation after five idle minutes, model still loaded"
  grep "dictation: audio" $S/data-$dev/run.log | tail -1 | sed -E 's/^[0-9.]+ INFO //; s/ level=[0-9.]+//; s/ app=.*//'
  kill -TERM $PID; sleep 2
  echo "== idle unload, $dev"
  ready $dev $dev 05 CADENT_IDLE_UNLOAD_S=15
  sleep 20; echo "-- after the idle unload: $($H/gpu.sh)"; python3 -I $H/mem.py $PID
  $H/dictate.sh $PID 1 4 0.4
  echo "-- first dictation after the unload, a hold of 0.4 s"
  grep -E "speech:|dictation: audio" $S/data-$dev/run.log | tail -2 | sed -E 's/^[0-9.]+ INFO //; s/ level=[0-9.]+//; s/ app=.*//'
  kill -TERM $PID; sleep 2
done
