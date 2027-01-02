#!/bin/sh
# usage: live-run.sh <log> <executable> [VAR=value...]   the preview on the live session: scratch data, cache and config,
#   nothing inserted anywhere. Prints the pid.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; LOG=$1; EXE=$2; shift 2
setsid env CADENT_DATA_DIR=$S/d/live XDG_CACHE_HOME=$S/xdg3/cache XDG_CONFIG_HOME=$S/xdg3/config CADENT_ONLY_APP=__none__ CADENT_TEST_SIGNALS=1 "$@" "$EXE" >"$LOG" 2>&1 &
echo $!
