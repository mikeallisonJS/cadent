#!/bin/sh
# Runs inside nest.sh: the X11 tier's pill, single instance, run at login and tray signals, on the private X server.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; N=$S/nest; PY=${CADENT_PY:-python3}; D=${DATA:-$S/d/x11}
OUT=$N/out-x11-slice; rm -rf $OUT; mkdir -p $OUT; c=$S/bin/cadent
Xwayland :77 -geometry 1024x768 -noreset -ac >$OUT/xwayland.log 2>&1 &
X=$!; sleep 2; export DISPLAY=:77
QT_QPA_PLATFORM=xcb $PY $(dirname "$0")/text_target.py $OUT/target.jsonl "clipboard before dictation" >$OUT/target.log 2>&1 &
H=$!; sleep 3
W=$(xdotool search --name "cadent test target" | head -1); xdotool windowfocus $W
export XDG_SESSION_TYPE=x11 CADENT_DATA_DIR=$D CADENT_TEST_SIGNALS=1 CADENT_LOG_TEXT=1 CADENT_FAKE_MIC=$S/clips/c11.wav; unset WAYLAND_DISPLAY
$c >$OUT/cadent.log 2>&1 &
C=$!; sleep 8
echo "== a second copy on the same data directory"; $c >$OUT/second.log 2>&1; echo "   exit $? after: $(grep -o 'already running.*' $OUT/second.log)"; echo "   lock: $(ls $D/cadent-rs.lock)"
shot() { CADENT_DATA_DIR= QT_QPA_PLATFORM=xcb $PY $(dirname "$0")/screenshot.py $OUT/$1.png 362 628 300 120; }
echo "== pill"; $c signal $C down; sleep 1.2; shot recording; sleep 0.5; $c signal $C up; sleep 0.15; shot transcribing; sleep 3
$c signal $C pause; sleep 0.5; $c signal $C down; sleep 0.4; shot paused; $c signal $C up; sleep 2; $c signal $C pause; sleep 0.5
$c signal $C down; sleep 0.1; xdotool key a; sleep 0.3; $c signal $C up; sleep 1
echo "== run at login"; $c signal $C autostart; sleep 0.5; ls $XDG_CONFIG_HOME/autostart/; cat $XDG_CONFIG_HOME/autostart/*.desktop; grep -o '"autostart": [a-z]*' $D/config.json
$c signal $C autostart; sleep 0.5; echo "   after the second tick: $(ls $XDG_CONFIG_HOME/autostart/ | wc -l) entries; $(grep -o '"autostart": [a-z]*' $D/config.json)"
echo "== memory, loaded"; $(dirname "$0")/mem.sh $C
$c signal $C quit; sleep 1.5; kill $H $X 2>/dev/null
echo "== log"; cut -c16- $OUT/cadent.log | cut -c1-240; echo "== target"; grep '"text"' $OUT/target.jsonl | tail -1 | cut -c1-200
echo "   left running: $(pgrep -x 'cadent|cadent-speech|llama-server' | wc -l)"
