#!/bin/sh
# usage: nest.sh linux/tray.sh <out-dir>   the tray's "About Cadent…" and a click on the "learned" notification, on the
#   X11 tier, as an X client of a private Xwayland inside the nested session.
#   The tray's menu is read and clicked through its D-Bus menu interface. The notification service is a stand-in
#   (notice_server.py), because the nested session has none; it clicks the notification whose title holds "learned".
#   The rule is learned from a dictation whose typing is made to fail (CADENT_TEST_TYPING_FAILS) into a window this
#   script opened: a kdialog text box on the private X server, which is the only place the paste can land.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; H=$(dirname "$0"); OUT=$1; mkdir -p "$OUT"; BIN=${CADENT_BIN:-$S/bin}; D=$S/data-tray
PY=${CADENT_SYSTEM_PYTHON:-/usr/bin/python3}
rm -rf "$D" "$OUT/notices.log"; mkdir -p "$D/models"; ln -s "$S/data-pkg/models/transcribe-cpp" "$D/models/transcribe-cpp"
printf '{\n  "stt_model": "parakeet-tdt_ctc-110m",\n  "stt_device": "cpu",\n  "setup_complete": true\n}\n' > "$D/config.json"
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
/usr/lib/at-spi2-registryd >"$OUT/registryd.log" 2>&1 &
R=$!
$PY $H/notice_server.py "$OUT/notices.log" --click learned >"$OUT/notice-server.log" 2>&1 &
N=$!
Xwayland :${XDISPLAY:-79} -shm -geometry 1600x1000 -noreset -ac >"$OUT/xwayland.log" 2>&1 &
X=$!; sleep 2
export DISPLAY=:${XDISPLAY:-79} XDG_SESSION_TYPE=x11 QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1; unset WAYLAND_DISPLAY
QT_QPA_PLATFORM=xcb kdialog --title "cadent test target" --inputbox "a place for the paste to land" >"$OUT/kdialog.log" 2>&1 &
K=$!; sleep 4
T=$(xdotool search --pid $K --name "cadent test target" | tail -1)
xdotool windowfocus "$T"; xprop -root -f _NET_ACTIVE_WINDOW 32x -set _NET_ACTIVE_WINDOW "$T"
echo "target window $T: $(xprop -id "$T" WM_CLASS | tr -d '\n')"
export CADENT_DATA_DIR="$D" CADENT_TEST_SIGNALS=1 CADENT_LOG_TEXT=1 CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_UI_NO_MIC=1 CADENT_TEST_TYPING_FAILS=1
"$BIN/cadent" >"$OUT/cadent.log" 2>&1 &
C=$!
for i in $(seq 1 60); do grep -q 'ready in [0-9]* ms' "$D/cadent-rs.log" 2>/dev/null && break; sleep 1; done
window() { ps -eo pid,ppid,args | awk -v parent=$C '$2==parent && /cadent-settings/' | tail -1 | cut -c1-230; }
echo "=== the tray's menu"; $PY $H/../tray_menu.py org.kde.StatusNotifierItem-$C-1 2>&1 | cut -c1-160
echo "=== About Cadent…, clicked through the menu's own interface"
$PY $H/../tray_menu.py org.kde.StatusNotifierItem-$C-1 About 2>&1 | tail -1; sleep 4
echo "window: $(window)"; W=$(window | awk '{print $1}')
$PY $H/atspi.py $W "$OUT/about-from-the-tray.txt" >/dev/null 2>&1
grep -c "page tab name='About'.*selected" "$OUT/about-from-the-tray.txt" | sed 's/^/About tab selected: /'
grep -i "image\|slint\|licen" "$OUT/about-from-the-tray.txt" | sed 's/^ *//' | cut -c1-150
import -window root -crop 940x680+0+0 +repage "$OUT/about-from-the-tray.png"
kill $W 2>/dev/null; sleep 2
echo "=== a dictation whose typing fails, into the kdialog box"
FOCUS=$(xdotool getwindowfocus); [ "$(xdotool getwindowpid "$FOCUS" 2>/dev/null)" = "$K" ] || xdotool windowfocus "$T"
echo "focus is on window $(xdotool getwindowfocus) of pid $(xdotool getwindowpid "$(xdotool getwindowfocus)") (kdialog is $K)"
if [ "$(xdotool getwindowpid "$(xdotool getwindowfocus)")" = "$K" ]; then kill -USR1 $C; sleep 1.5; kill -USR2 $C; sleep ${DICTATE_WAIT:-14}; else echo "the focus is not the target's: nothing dictated"; fi
echo "the box holds: $($PY $H/atspi_act.py tree kdialog 2>/dev/null | grep -c . ) elements; $($PY $H/atspi.py $K 2>/dev/null | grep -i 'text=' | sed 's/^ *//' | cut -c1-200)"
echo "=== the notification service heard"; cat "$OUT/notices.log" | cut -c1-230
sleep 4
echo "window after the click: $(window)"; W=$(window | awk '{print $1}')
[ -n "$W" ] && $PY $H/atspi.py $W "$OUT/overrides-from-the-notice.txt" >/dev/null 2>&1
grep "page tab name='App overrides'\|list item\|Strategy\|How Cadent inserts text into" "$OUT/overrides-from-the-notice.txt" 2>/dev/null | sed 's/^ *//' | cut -c1-170
echo "config.json: $(grep -A3 '"process"' "$D/config.json" | tr -d '\n' | cut -c1-200)"
"$BIN/cadent" signal $C quit; sleep 2
kill $K $N $R $X 2>/dev/null
echo "=== resident log"; grep -h 'dictation:\|notice\|window:\|learn' "$D/cadent-rs.log" | sed 's/^[0-9.]* //' | cut -c1-240
