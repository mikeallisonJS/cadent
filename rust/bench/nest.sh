#!/bin/sh
# usage: nest.sh <command...>   runs the command inside a private bus and a headless KWin
# NEST_KWIN_ARGS adds arguments to that KWin, such as "--width 1600 --height 1000" for a larger screen.
# NEST_DESKTOP names the desktop the session says it is (KDE unless given); the compositor is KWin either way.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; N=$S/nest
export XDG_RUNTIME_DIR=$N/run XDG_CONFIG_HOME=$N/config XDG_DATA_HOME=$N/data XDG_CACHE_HOME=$N/cache
export XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=${NEST_DESKTOP:-KDE} KDE_SESSION_VERSION=6 KDE_FULL_SESSION=true WAYLAND_DISPLAY=wl-nest
unset DISPLAY DBUS_SESSION_BUS_ADDRESS XAUTHORITY
exec dbus-run-session -- sh -c 'kwin_wayland --virtual $NEST_KWIN_ARGS --socket wl-nest --no-lockscreen >$XDG_RUNTIME_DIR/kwin.log 2>&1 & K=$!; sleep 3; "$@"; R=$?; kill $K; exit $R' sh "$@"
