#!/bin/sh
# usage (inside nest.sh x11-run.sh): leash.sh
# ends the resident process three ways with cleanup loaded, and shows what is left each time
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; D=$S/d/clean; c=$S/bin/cadent
sed -i "s/\"stt_device\": \"[a-z]*\"/\"stt_device\": \"auto\"/; s/\"llm_runtime\": \"[a-z]*\"/\"llm_runtime\": \"auto\"/; s/\"cleanup_mode\": [a-z]*/\"cleanup_mode\": true/; s/\"paused\": [a-z]*/\"paused\": false/" $D/config.json
mine() { for p in $(pgrep -x 'cadent|cadent-speech|llama-server'); do case "$(readlink /proc/$p/exe 2>/dev/null)" in $S/*) printf "%s(%s) " "$(cat /proc/$p/comm)" $p;; esac; done; echo; }
for how in KILL TERM quit worker-TERM; do
  CADENT_DATA_DIR=$D CADENT_TEST_SIGNALS=1 CADENT_ONLY_APP=__none__ CADENT_NO_TOASTS=1 CADENT_LLAMA_SERVER=$S/llama-server/llama-server CADENT_FAKE_MIC=$S/clips/c03.wav $c >$S/leash-$how.log 2>&1 &
  C=$!
  n=0; while ! grep -q 'cleanup: ready' $S/leash-$how.log && [ $n -lt 300 ]; do sleep 0.2; n=$((n+1)); done; sleep 1
  echo "== $how: before: $(mine)"
  case $how in
    KILL) kill -KILL $C;;
    TERM) kill -TERM $C;;
    quit) $c signal $C quit;;
    worker-TERM) L=$(pgrep -P $C -x llama-server); kill -TERM $L; sleep 1; echo "   llama-server ended from outside: $(mine)"; $c signal $C down; sleep 0.3; $c signal $C up; sleep 3; grep -o 'cleanup.*\|notice.*' $S/leash-$how.log | tail -2 | cut -c1-160 | sed 's/^/   /'; kill -KILL $C;;
  esac
  for t in 0.2 1 3; do sleep $t; echo "   after ${t}s more: $(mine)"; done
done
