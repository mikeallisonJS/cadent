#!/bin/sh
# usage: nest.sh linux/pages.sh <out-dir> [looks]   every page of Cadent's three windows on scratch data, inside the nested session:
#   its own pixels, its AT-SPI tree (read over the accessibility bus; no screen reader), and its memory while open.
# X11=1 opens them as X clients of a private Xwayland inside the nested session instead, and the picture is then the X
# server's own of its screen, cut to the window. A11Y=0 leaves accessibility off and reads no tree, for memory without it.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; H=$(dirname "$0"); OUT=$1; LOOKS=${2:-"dark light"}
PY=${CADENT_SYSTEM_PYTHON:-/usr/bin/python3}; EXE=${CADENT_SETTINGS:-$S/bin/cadent-settings}; DATA=${DATA:-$S/data-ui}
mkdir -p "$OUT/atspi"
$PY $H/ui_data.py "$DATA"
if [ "${A11Y:-1}" = 1 ]; then
  # The registry is started by hand: the accessibility bus of a session with no systemd of its own cannot start it.
  busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
  /usr/lib/at-spi2-registryd >"$OUT/registryd.log" 2>&1 &
  REGISTRY=$!
fi
if [ -n "$X11" ]; then
  Xwayland :${XDISPLAY:-78} -shm -geometry 1600x1000 -noreset -ac >"$OUT/xwayland.log" 2>&1 &
  X=$!; sleep 2
  export DISPLAY=:${XDISPLAY:-78} XDG_SESSION_TYPE=x11; unset WAYLAND_DISPLAY
fi
page() {
  NAME=$1; WINDOW=$2; PANE=$3; DO=$4; STEP=$5
  for LOOK in $LOOKS; do
    rm -f "$OUT/$NAME-$LOOK.png"; SNAP="$OUT/$NAME-$LOOK.png"; [ -n "$X" ] && SNAP=
    CADENT_UI_LOOK=$LOOK CADENT_UI_DO="$DO" CADENT_UI_STEP="$STEP" CADENT_UI_NO_MIC=1 CADENT_UI_SNAPSHOT="$SNAP" \
      $EXE --data-dir "$DATA" --window $WINDOW ${PANE:+--pane $PANE} ${SESSION:+--session "$SESSION"} >"$OUT/$NAME-$LOOK.log" 2>&1 &
    P=$!
    sleep ${STAY:-3}
    printf '%s %s: %s' "$NAME" "$LOOK" "$($H/mem.sh $P)"
    if [ "$LOOK" = dark ] && [ -n "$REGISTRY" ]; then
      printf ' | %s' "$($PY $H/atspi.py $P "$OUT/atspi/$NAME.txt" 2>/dev/null)"; printf ' | after the tree was read: %s' "$($H/mem.sh $P)"
    fi
    echo
    [ -n "$X" ] && import -window root -crop 940x680+0+0 +repage "$OUT/$NAME-$LOOK.png"
    kill $P 2>/dev/null; wait $P 2>/dev/null
  done
}
if [ -n "$ONLY" ]; then for only in $ONLY; do page $only settings $only; done; ONLY_DONE=1; fi
[ -n "$ONLY_DONE" ] || {
page general settings general
page hotkeys settings hotkeys
page speech settings speech
page vocabulary settings vocabulary
page overrides settings overrides
page history-pane settings history
page about settings about
page history history ""
page history-detail history "" "rows,0,;rows.open,0,"
page history-delete-all history "" "delete.all,0,"
page wizard-1-welcome wizard "" "" 0
page wizard-2-basics wizard "" "" 1
page wizard-3-model wizard "" "" 2
page wizard-4-hotkey wizard "" "" 3
page wizard-5-done wizard "" "" 4
page wizard-permission wizard "" "" permission
}
[ -n "$X" ] && kill $X 2>/dev/null
[ -n "$REGISTRY" ] && kill $REGISTRY 2>/dev/null
grep -h 'window: on' "$DATA/cadent-settings.log" | sed 's/^[0-9.]* //' | sort | uniq -c
