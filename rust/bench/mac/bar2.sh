#!/bin/sh
# usage: bar2.sh   hotkey release to text: seven dictations a clip after one thrown away
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0")
for dev in auto cpu; do
  for clip in 03 05 07; do
    D=$S/data-$dev; : > $D/run.log
    PID=$($H/start.sh $dev $clip); sleep 14
    $H/dictate.sh $PID 8 4
    kill -TERM $PID; sleep 2
    echo "== device=$dev clip=$clip load=$(sysctl -n vm.loadavg)"
    grep -E "speech:|dictation: audio" $D/run.log | sed -E 's/^[0-9.]+ INFO //; s/ level=[0-9.]+//; s/ app=.*//'
    grep "dictation: audio" $D/run.log | tail -7 | sed -E 's/.*release_to_text_ms=([0-9]+).*/\1/' | sort -n | awk '{v[NR]=$1} END{printf "median release_to_text_ms=%d of %d (min %d, max %d)\n", v[int((NR+1)/2)], NR, v[1], v[NR]}'
  done
done
