#!/bin/sh
# Runs inside nest.sh: a private rootful Xwayland, an X text target, the prototype on the X11 tier.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; N=$S/nest; PY=${CADENT_PY:-python3}
OUT=$N/out-x11-$1; rm -rf $OUT; mkdir -p $OUT
Xwayland :77 -geometry 1024x768 -noreset -ac >$OUT/xwayland.log 2>&1 &
X=$!
sleep 2
export DISPLAY=:77
QT_QPA_PLATFORM=xcb $PY $(dirname "$0")/text_target.py $OUT/target.jsonl "clipboard before dictation" >$OUT/harness.log 2>&1 &
H=$!
sleep ${GAP:-3}
W=$(xdotool search --name "cadent test target" | head -1); xdotool windowfocus $W; echo "focused window $W"
if [ -n "$VMIC" ]; then MIC="PIPEWIRE_RUNTIME_DIR=/run/user/$(id -u) PIPEWIRE_NODE=cadent-test-mic"; else MIC="CADENT_FAKE_MIC=$S/clips/${CLIP:-c03}.wav"; fi
env -u WAYLAND_DISPLAY XDG_SESSION_TYPE=x11 CADENT_DATA_DIR=${DATA:-$S/d/x11} CADENT_LOG_TEXT=1 $MIC $S/bin/cadent >$OUT/cadent.log 2>&1 &
C=$!
sleep ${WARM:-6}
for i in 1 ${REPEAT:-}; do
  if [ -n "$VMIC" ]; then
    (XDG_RUNTIME_DIR=/run/user/$(id -u) pw-cat -p -P '{ media.class = "Audio/Source" node.name = "cadent-test-mic" }' $S/clips/c22.wav >/dev/null 2>&1 &)
    sleep 0.7
  fi
  xdotool keydown Control_L keydown Super_L; sleep ${HOLD:-1.5}; xdotool keyup Super_L keyup Control_L
  sleep ${GAP:-3}
done
if [ -n "$MEM" ]; then sleep $MEM; $(dirname "$0")/mem.sh $C; fi
kill -TERM $C; sleep 1; kill $H $X 2>/dev/null
echo "--- cadent log"; cat $OUT/cadent.log
echo "--- target"; cat $OUT/target.jsonl
