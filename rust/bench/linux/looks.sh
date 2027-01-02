#!/bin/sh
# usage: nest.sh linux/looks.sh <out-dir>   the settings window following the desktop while it is open, as an X client of a
#   private Xwayland inside the nested session, so that the X server can be asked for a picture at any moment:
#   Plasma's colour scheme is changed under the open window, and its animation speed set to none.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; H=$(dirname "$0"); OUT=$1; mkdir -p "$OUT"
PY=${CADENT_SYSTEM_PYTHON:-/usr/bin/python3}; EXE=${CADENT_SETTINGS:-$S/bin/cadent-settings}; DATA=${DATA:-$S/data-ui}
P="org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.Settings"
$PY $H/ui_data.py "$DATA"
Xwayland :${XDISPLAY:-78} -shm -geometry 1600x1000 -noreset -ac >"$OUT/xwayland.log" 2>&1 &
X=$!; sleep 2
shot() { DISPLAY=:${XDISPLAY:-78} import -window root -crop 940x680+0+0 +repage "$OUT/$1.png"; echo "$1: $(busctl --user call $P ReadAll as 1 org.freedesktop.appearance | cut -c1-110)"; }
DISPLAY=:${XDISPLAY:-78} XDG_SESSION_TYPE=x11 WAYLAND_DISPLAY= CADENT_UI_NO_MIC=1 $EXE --data-dir "$DATA" --window settings --pane general >"$OUT/window.log" 2>&1 &
W=$!
sleep 4; shot follows-1-as-opened
for id in $(DISPLAY=:${XDISPLAY:-78} xdotool search --pid $W 2>/dev/null); do DISPLAY=:${XDISPLAY:-78} xprop -id $id WM_CLASS _NET_WM_NAME _NET_WM_PID 2>/dev/null | tr '\n' ';'; echo; done
plasma-apply-colorscheme BreezeDark 2>&1 | tail -1; sleep 4; shot follows-2-breeze-dark
plasma-apply-colorscheme BreezeLight 2>&1 | tail -1; sleep 4; shot follows-3-breeze-light
kill $W $X; wait $W 2>/dev/null
cat "$OUT/window.log"
