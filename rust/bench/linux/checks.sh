#!/bin/sh
# usage: nest.sh linux/checks.sh <out-dir>   what the smoke test does not show, inside the nested session on scratch data:
#   a chord Linux keeps for consoles at config load on both tiers and in the Hotkeys pane; the "Add app" list a linked
#   window is given; and every shared library each process has mapped, on Wayland and on X11.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; H=$(dirname "$0"); OUT=$1; mkdir -p "$OUT"
PY=${CADENT_SYSTEM_PYTHON:-/usr/bin/python3}; BIN=${CADENT_BIN:-$S/bin}; D=$S/data-checks
rm -rf "$D"; mkdir -p "$D/models"; ln -s "$S/data-pkg/models/transcribe-cpp" "$D/models/transcribe-cpp"
printf '{\n  "hotkey": "<ctrl>+<alt>+f9",\n  "cleanup_hotkey": "<ctrl>+<alt>+f2",\n  "stt_model": "parakeet-tdt_ctc-110m",\n  "stt_device": "cpu",\n  "setup_complete": true\n}\n' > "$D/config.json"
export CADENT_DATA_DIR="$D" CADENT_TEST_SIGNALS=1 CADENT_NO_TOASTS=1 CADENT_UI_NO_MIC=1 CADENT_ONLY_APP=nothing-at-all
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
/usr/lib/at-spi2-registryd >"$OUT/registryd.log" 2>&1 &
R=$!
libs() { awk '$6 ~ /\.so/ {print $6}' /proc/$1/maps | sed 's|.*/||' | sort -u | tr '\n' ' '; }
window() { ps -eo pid,ppid,args | awk -v parent=$C '$2==parent && /cadent-settings/{print $1}' | tail -1; }
tier() {
  rm -f "$D/cadent-rs.log"
  "$BIN/cadent" >"$OUT/cadent-$1.log" 2>&1 &
  C=$!
  for i in $(seq 1 60); do grep -q 'ready in [0-9]* ms' "$D/cadent-rs.log" 2>/dev/null && break; sleep 1; done
  echo "=== $1: the chords at config load"; grep -h 'hotkey' "$D/cadent-rs.log" | sed 's/^[0-9.]* //'
  kill -USR1 $C; sleep 1; kill -USR2 $C; sleep 6
  kill -XCPU $C; sleep 4; W=$(window)
  echo "=== $1: libraries mapped"
  echo "resident: $(libs $C)"
  echo "speech worker: $(libs $(pgrep -P $C -f cadent-speech | head -1))"
  echo "window: $(libs $W)"
  $PY $H/atspi_act.py press cadent-settings "page tab" "Hotkeys" >/dev/null 2>&1; sleep 2
  echo "=== $1: the Hotkeys pane says"; $PY $H/atspi.py $W 2>/dev/null | grep -i "console\|desktop shortcut can't use\|Ctrl+" | sed 's/^ *//' | cut -c1-240
  [ -n "$DISPLAY" ] && import -window root -crop 940x680+0+0 +repage "$OUT/hotkeys-console-chord-$1.png"
  $PY $H/atspi_act.py press cadent-settings "page tab" "App overrides" >/dev/null 2>&1; sleep 2
  $PY $H/atspi.py $W "$OUT/overrides-linked-$1.txt" >/dev/null 2>&1
  echo "=== $1: the Add app box"; grep -i "add app\|entry\|combo" "$OUT/overrides-linked-$1.txt" | sed 's/^ *//' | cut -c1-200 | head -8
  "$BIN/cadent" signal $C quit; sleep 3
}
tier wayland
Xwayland :${XDISPLAY:-79} -shm -geometry 1600x1000 -noreset -ac >"$OUT/xwayland.log" 2>&1 &
X=$!; sleep 2
WL=$WAYLAND_DISPLAY; export DISPLAY=:${XDISPLAY:-79} XDG_SESSION_TYPE=x11; unset WAYLAND_DISPLAY
tier x11
kill $X $R 2>/dev/null
