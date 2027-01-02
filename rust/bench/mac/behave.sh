#!/bin/sh
# usage: behave.sh   the worker's exit paths and the checks that send no input
# The worker is started through a wrapper that writes down how it ended.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0"); D=$S/data-auto; B=$S/target/release
CADENT_DATA_DIR=$S/data-none; export CADENT_DATA_DIR
W=$S/worker-wrapper.sh; E=$S/worker-exit.txt
printf '#!/bin/sh\n%s/cadent-speech "$@"\necho "worker exit status $?" >> %s\n' $B $E > $W; chmod +x $W
reports() { ls $HOME/Library/Logs/DiagnosticReports 2>/dev/null | grep -c -i '^cadent'; }
worker() { pgrep -f "cadent-speech --worker" | head -1; }
gone() { pgrep -f "cadent-speech --worker" >/dev/null && echo "worker still alive" || echo "worker gone"; }
up() { : > $D/run.log; : > $E; PID=$($H/start.sh auto 05 CADENT_SPEECH_WORKER=$W CADENT_IDLE_UNLOAD_S=3600); until grep -q "ready in" $D/run.log; do sleep 0.1; done; }
said() { grep -E "WARN|speech:|dictation: audio" $D/run.log | tail -4 | sed -E 's/^[0-9.]+ //; s/ level=[0-9.]+//; s/ app=.*//'; }
R0=$(reports)

echo "== grants, read without asking"; $B/cadent permissions

echo "== SIGTERM to the resident process: the worker is told to unload"
up; kill -TERM $PID; sleep 2; cat $E; gone

echo "== SIGKILL to the resident process, model loaded on Metal"
up; kill -KILL $PID; sleep 2; cat $E; gone

echo "== SIGKILL to the resident process in the middle of a run"
up; kill -USR1 $PID; sleep 0.3; kill -USR2 $PID; sleep 0.03; kill -KILL $PID; sleep 3; cat $E; gone

echo "== SIGTERM to the worker itself, model loaded on Metal; then a dictation"
up; kill -TERM $(worker); sleep 2; cat $E
$H/dictate.sh $PID 1 6 0.4; said
kill -TERM $PID; sleep 2

echo "== SIGKILL to the worker between dictations; then a dictation"
up; kill -KILL $(worker); sleep 1; cat $E
$H/dictate.sh $PID 1 6 0.4; said
kill -TERM $PID; sleep 2

echo "== a switch set from Rust reaches the engine"
CADENT_ENGINE_LOG=1 $B/cadent-speech bench --in-process --model $D/models/transcribe-cpp/parakeet-tdt-0.6b-v2-Q4_K_M.gguf --clips $S/audio/03.wav --runs 1 --engine-env GGML_METAL_RESIDENCY_KEEP_ALIVE_S=7 > $S/logs/engine-env.txt 2>&1
echo "in-process bench exit status $?"; grep -E "keep_alive|^clip=" $S/logs/engine-env.txt | sed 's/ text=.*//'

echo "== the status item and the pill, with no dictation"; $B/cadent shown-check

echo "== crash reports named cadent: $R0 before, $(reports) after"
