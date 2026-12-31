#!/bin/sh
# usage: nest.sh linux/vulkan.sh <out-dir>   the speech worker with and without a Vulkan loader, by this process's own
#   environment only; no file of the system is moved, renamed or shadowed.
#   1. CADENT_TEST_NO_VULKAN: the loader counts as missing. The GPU rung has nothing, and the CPU runs.
#   2. VK_DRIVER_FILES names no driver: the loader is there and finds no device. The same, by the engine's own answer.
#   3. As the machine is, on the CPU rung: the worker's own four functions reach the real loader.
# Needs the 110M model under data-pkg (linux/smoke.sh fetches it) and clips/jfk.wav.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; OUT=$1; mkdir -p "$OUT"; BIN=${CADENT_BIN:-$S/bin}; D=$S/data-vulkan
echo "needed by the worker: $(readelf -d "$BIN/cadent-speech" | awk '/NEEDED/{gsub(/[\[\]]/,"",$5); printf "%s ", $5}')"
echo "Vulkan functions it publishes: $(nm -D "$BIN/cadent-speech" | grep -c ' vk')"
run() {
  NAME=$1; DEVICE=$2; shift 2
  rm -rf "$D"; mkdir -p "$D/models"; ln -s "$S/data-pkg/models/transcribe-cpp" "$D/models/transcribe-cpp"
  printf '{\n  "stt_model": "parakeet-tdt_ctc-110m",\n  "stt_device": "%s",\n  "setup_complete": true\n}\n' "$DEVICE" > "$D/config.json"
  env "$@" CADENT_DATA_DIR="$D" CADENT_TEST_SIGNALS=1 CADENT_LOG_TEXT=1 CADENT_NO_TOASTS=1 CADENT_ENGINE_LOG=1 \
    CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all "$BIN/cadent" >"$OUT/$NAME.log" 2>&1 &
  C=$!
  for i in $(seq 1 60); do grep -q 'ready in [0-9]* ms' "$D/cadent-rs.log" 2>/dev/null && break; sleep 1; done
  W=$(pgrep -P $C -f cadent-speech | head -1)
  echo "=== $NAME (stt_device $DEVICE): the worker has mapped: $(awk '$6 ~ /vulkan|nvidia|libGLX|libEGL/ {print $6}' /proc/$W/maps | sed 's|.*/||' | sort -u | tr '\n' ' ')"
  kill -USR1 $C; sleep 1.5; kill -USR2 $C; sleep ${DICTATE_WAIT:-12}
  "$BIN/cadent" signal $C quit; sleep 2
  grep -h 'speech:\|dictation: text\|Vulkan\|vulkan' "$D/cadent-rs.log" "$OUT/$NAME.log" | sed 's/^[0-9.]* //' | sort -u | cut -c1-230
}
run no-loader auto CADENT_TEST_NO_VULKAN=1
run no-driver auto VK_DRIVER_FILES=/nonexistent/none.json VK_ICD_FILENAMES=/nonexistent/none.json
run as-it-is cpu A=1
