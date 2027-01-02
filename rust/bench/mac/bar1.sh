#!/bin/sh
# usage: bar1.sh [resident]   idle memory and CPU with the worker unloaded, before and after a dictation
# With "resident", the same code runs as one executable.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0"); D=$S/data-auto
[ "$1" = resident ] && { CADENT_BIN=$S/target/release/cadent-speech; CADENT_ARGS=resident; export CADENT_BIN CADENT_ARGS; }
: > $D/run.log
PID=$($H/start.sh auto 05 CADENT_IDLE_UNLOAD_S=5)
sleep 25; echo "== before any dictation (model loaded once at launch, then unloaded)"
python3 -I $H/mem.py $PID 13 10
$H/dictate.sh $PID 1 20; echo "== after a dictation from a clip, worker unloaded again"
python3 -I $H/mem.py $PID 13 10
kill -TERM $PID; sleep 2
sed -E 's/^[0-9.]+ //' $D/run.log
