#!/bin/sh
# usage: nest.sh linux/wlroots.sh <out-dir>   typing through zwp_virtual_keyboard_v1, against a stand-in compositor.
#   No wlroots compositor is installed here, and KWin does not offer the protocol. fake_wlroots.py listens as a
#   compositor that offers it, compiles each keymap the client uploads with libxkbcommon, as wlroots does, and looks
#   every key up in it. Nothing is drawn and no window exists, so what is shown is what Cadent sends, not what an app
#   on Sway or Hyprland receives.
#   1. The test driver types text with characters no layout has, and presses a paste chord.
#   2. The resident process, told it is on Sway, dictates a clip with no paste rung, so the transcript is typed.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; H=$(dirname "$0"); OUT=$1; mkdir -p "$OUT"; BIN=${CADENT_BIN:-$S/bin}; D=$S/data-wlroots
PY=${CADENT_SYSTEM_PYTHON:-/usr/bin/python3}
rm -f "$OUT/compositor.log"
$PY $H/fake_wlroots.py "$XDG_RUNTIME_DIR/wl-fake" "$OUT/compositor.log" >"$OUT/fake.log" 2>&1 &
F=$!; sleep 1
export WAYLAND_DISPLAY=wl-fake XDG_CURRENT_DESKTOP=sway XDG_SESSION_TYPE=wayland
echo "=== the driver types and presses a chord"
"$BIN/cadent" virtual-keyboard type 'naïve café — ✓ 日本語 😀'; echo "type: exit $?"
"$BIN/cadent" virtual-keyboard chord ctrl+shift+v; echo "chord: exit $?"
sleep 1; cat "$OUT/compositor.log"; : > "$OUT/compositor.log"
echo "=== a dictation typed by the resident process"
rm -rf "$D"; mkdir -p "$D/models"; ln -s "$S/data-pkg/models/transcribe-cpp" "$D/models/transcribe-cpp"
printf '{\n  "stt_model": "parakeet-tdt_ctc-110m",\n  "stt_device": "cpu",\n  "setup_complete": true\n}\n' > "$D/config.json"
CADENT_DATA_DIR="$D" CADENT_TEST_SIGNALS=1 CADENT_LOG_TEXT=1 CADENT_NO_TOASTS=1 CADENT_PASTE=none CADENT_TEST_NO_VULKAN=1 \
  CADENT_FAKE_MIC="$S/clips/jfk.wav" "$BIN/cadent" >"$OUT/cadent.log" 2>&1 &
C=$!
for i in $(seq 1 60); do grep -q 'ready in [0-9]* ms' "$D/cadent-rs.log" 2>/dev/null && break; sleep 1; done
kill -USR1 $C; sleep 1.5; kill -USR2 $C; sleep ${DICTATE_WAIT:-12}
"$BIN/cadent" signal $C quit; sleep 2
grep -h 'platform:\|dictation:' "$D/cadent-rs.log" | sed 's/^[0-9.]* //' | cut -c1-230
echo "--- the compositor saw"; grep -c 'down' "$OUT/compositor.log" | sed 's/$/ keys pressed/'; grep 'keymap\|created' "$OUT/compositor.log" | sort | uniq -c; tail -1 "$OUT/compositor.log"
kill $F 2>/dev/null
