#!/bin/sh
# usage: reap.sh   ends whatever the nested session left running, and nothing else:
# only this user's processes whose XDG_RUNTIME_DIR is the nest's own, which no other session has.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; RUN=$S/nest/run
for pid in $(pgrep -u "$(id -u)"); do
  [ "$pid" = "$$" ] && continue
  if tr '\0' '\n' < /proc/$pid/environ 2>/dev/null | grep -qx "XDG_RUNTIME_DIR=$RUN"; then
    echo "left running: $pid $(ps -o args= -p $pid 2>/dev/null | cut -c1-100)"
    kill "$pid" 2>/dev/null
  fi
done
grep " $RUN" /proc/mounts && echo "still mounted under $RUN"
exit 0
