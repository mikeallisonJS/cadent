#!/bin/sh
# usage: dictate.sh <pid> <count> <gap-s> [<hold-s>]   hold and release the stand-in hotkey
for i in $(seq 1 $2); do
  kill -USR1 $1; sleep ${4:-0.5}; kill -USR2 $1; sleep $3
done
