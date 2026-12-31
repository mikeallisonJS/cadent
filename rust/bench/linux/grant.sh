#!/bin/sh
# usage: QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1 nest.sh linux/grant.sh <out-dir>   the Wayland tier's permission, asked for
#   from the window: what the banner says, what "Ask my desktop" has the portal do, and the desktop's own dialog as
#   its accessibility tree. Nothing is typed or clicked; the dialog's button is pressed through AT-SPI, inside the
#   nested session.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; H=$(dirname "$0"); OUT=$1; mkdir -p "$OUT"
PY=${CADENT_SYSTEM_PYTHON:-/usr/bin/python3}; BIN=${CADENT_BIN:-$S/bin}; D=$S/data-grant
rm -rf "$D"; mkdir -p "$D/models"; ln -s "$S/data-pkg/models/transcribe-cpp" "$D/models/transcribe-cpp"
printf '{ "stt_model": "parakeet-tdt_ctc-110m", "stt_device": "cpu", "setup_complete": true, "injection_strategy": "type" }\n' > "$D/config.json"
export CADENT_DATA_DIR="$D" CADENT_TEST_SIGNALS=1 CADENT_UI_NO_MIC=1 CADENT_ONLY_APP=nothing-at-all
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
/usr/lib/at-spi2-registryd >"$OUT/registryd.log" 2>&1 &
R=$!
window() { ps -eo pid,ppid,args | awk -v parent=$C '$2==parent && /cadent-settings/{print $1}' | tail -1; }
said() { grep -h "$1" "$D/cadent-rs.log" | sed 's/^[0-9.]* //' | cut -c1-240; }
"$BIN/cadent" >"$OUT/cadent.log" 2>&1 &
C=$!
for i in $(seq 1 60); do grep -q 'ready in [0-9]* ms' "$D/cadent-rs.log" 2>/dev/null && break; sleep 1; done
echo "=== at start"; said 'platform:\|portal'
echo "tray menu offers it: $($PY $H/../tray_menu.py org.kde.StatusNotifierItem-$C-1 2>/dev/null | grep -c 'Ask my desktop')"
kill -XCPU $C; sleep 5; W=$(window)
echo "=== the window's banner"; $PY $H/atspi.py $W 2>/dev/null | grep -i -B1 -A1 'ask my desktop' | sed 's/^ *//' | cut -c1-220
echo "=== Ask my desktop, pressed"; $PY $H/atspi_act.py press cadent-settings button "Ask my desktop" 2>/dev/null | tail -1; sleep 6
echo "applications on the accessibility bus: $($PY $H/atspi_act.py list 2>/dev/null | tr '\n' ' ')"
for app in xdg-desktop-portal-kde; do $PY $H/atspi_act.py tree $app 2>/dev/null | sed 's/^ *//' | grep -v '^filler\|^panel\|^$' | cut -c1-200 | head -30; done
said 'portal\|permission\|typing'
if [ -n "$GRANT" ]; then
  echo "=== the desktop's dialog answered: $GRANT"; $PY $H/atspi_act.py press xdg-desktop-portal-kde "push button" "$GRANT" 2>/dev/null | tail -1; sleep 5
  said 'portal\|permission\|typing' | tail -4
  echo "the banner after: $($PY $H/atspi.py $W 2>/dev/null | grep -c -i 'ask my desktop')"
fi
"$BIN/cadent" signal $C quit; sleep 3; kill $R 2>/dev/null
