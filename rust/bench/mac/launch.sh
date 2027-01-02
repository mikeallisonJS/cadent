#!/bin/sh
# usage: launch.sh   launch to ready only: a worker name macOS has not seen, then later runs
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0")
now() { perl -MTime::HiRes=time -e 'printf "%.3f\n", time'; }
ready() {
  D=$S/data-$1; : > $D/run.log; T0=$(now); shift
  PID=$($H/start.sh "$@")
  until grep -q -E "speech: .* ready in|did not come up" $D/run.log; do sleep 0.05; done
  grep "speech:" $D/run.log | tail -1 | awk -v t0=$T0 '{printf "  launch_to_ready=%.2f s  ", $1-t0}'
  grep "speech:" $D/run.log | tail -1 | sed -E 's/^[0-9.]+ INFO speech: [^ ]+ //'
  kill -TERM $PID; sleep 2
}
FIRST=$S/target/release/cadent-speech-first-$(date +%s)
cp $S/target/release/cadent-speech $FIRST
echo "== a worker name macOS has not seen, twice"
ready auto auto 05 CADENT_SPEECH_WORKER=$FIRST; ready auto auto 05 CADENT_SPEECH_WORKER=$FIRST
mv "$FIRST" "$S/logs/worker-copy-used-for-first-run"
for dev in auto cpu; do
  echo "== later runs, $dev"
  for run in 1 2 3; do ready $dev $dev 05; done
done
