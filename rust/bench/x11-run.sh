#!/bin/sh
# Runs inside nest.sh: a private X server, then the command given, with DISPLAY set and the X11 tier chosen.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}
Xwayland :77 -geometry 1024x768 -noreset -ac >/dev/null 2>&1 &
X=$!; sleep 2
export DISPLAY=:77 XDG_SESSION_TYPE=x11; unset WAYLAND_DISPLAY
"$@"; R=$?
kill $X 2>/dev/null; exit $R
