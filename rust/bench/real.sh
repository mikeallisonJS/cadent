#!/bin/sh
# usage: real.sh <logfile> [VAR=value...]   the prototype on the live session: a scratch data directory, nothing inserted anywhere, no notifications
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}
LOG=$1; shift
exec env CADENT_DATA_DIR=${DATA:-$S/d/real} CADENT_ONLY_APP=__none__ CADENT_NO_TOASTS=1 "$@" $S/bin/cadent >"$LOG" 2>&1
