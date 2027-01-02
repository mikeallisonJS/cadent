#!/bin/sh
# usage: bar1.sh <pid> <samples> <interval-s>   idle memory and CPU of the process tree
PID=$1; T0=$(awk '{print $14+$15}' /proc/$PID/stat); W0=$(date +%s.%N)
for i in $(seq 1 $2); do
  sleep $3
  printf "t+%ss " $((i*$3)); $(dirname "$0")/mem.sh $PID | tail -1
done
T1=$(awk '{print $14+$15}' /proc/$PID/stat); W1=$(date +%s.%N)
awk -v a=$T0 -v b=$T1 -v w0=$W0 -v w1=$W1 -v hz=$(getconf CLK_TCK) 'BEGIN{printf "CPU: %.0f ticks over %.0f s = %.3f%% of one core\n", b-a, w1-w0, 100*(b-a)/hz/(w1-w0)}'
