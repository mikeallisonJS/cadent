#!/bin/sh
# usage: nest.sh linux/cleanup.sh <directory of a package's files> <out-dir>   cleanup through the package's own
#   llama-server, on the processor, from a clip. The smallest of the four cleanup models (0.8 GB) is fetched by the
#   app's own downloader the first time and kept under models-llm in scratch.
#   1. The Vulkan loader there and no driver named (VK_DRIVER_FILES): no GPU is on offer, and none is touched.
#   2. No loader file at all, in a mount namespace of the process's own (bubblewrap, as linux/vulkan.sh has it):
#      llama-server's Vulkan backend is a library that cannot load.
# Needs the 110M model under data-pkg (linux/smoke.sh fetches it) and clips/jfk.wav.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; H=$(dirname "$0"); PKG=$1; OUT=$2; mkdir -p "$OUT"; D=$S/data-cleanup
MODEL=Llama-3.2-1B-Instruct-Q4_K_M.gguf
said() { grep -h "$1" "$D/cadent-rs.log" | sed 's/^[0-9.]* //' | cut -c1-${2:-230}; }
run() {
  NAME=$1; shift
  rm -rf "$D"; mkdir -p "$D/models/llm"; ln -s "$S/data-pkg/models/transcribe-cpp" "$D/models/transcribe-cpp"
  [ -f "$S/models-llm/$MODEL" ] && ln -s "$S/models-llm/$MODEL" "$D/models/llm/$MODEL"
  printf '{ "stt_model": "parakeet-tdt_ctc-110m", "stt_device": "cpu", "setup_complete": true, "cleanup_mode": true, "llm_model_path": "%s" }\n' "$D/models/llm/$MODEL" > "$D/config.json"
  env "$@" CADENT_DATA_DIR="$D" CADENT_TEST_SIGNALS=1 CADENT_LOG_TEXT=1 CADENT_NO_TOASTS=1 CADENT_FAKE_MIC="$S/clips/jfk.wav" \
    CADENT_ONLY_APP=nothing-at-all $WRAP "$PKG/cadent-rs" >"$OUT/$NAME.log" 2>&1 &
  C=$!
  for i in $(seq 1 900); do grep -q 'cleanup: ready on\|cleanup: unusable\|cleanup unavailable' "$D/cadent-rs.log" 2>/dev/null && break; sleep 1; done
  while [ "$(cat /proc/$C/comm 2>/dev/null)" != cadent-rs ] && [ -n "$(pgrep -P $C | head -1)" ]; do C=$(pgrep -P $C | head -1); done
  L=$(pgrep -P $C -f llama-server | head -1)
  echo "=== $NAME: llama-server has mapped: $(awk '$6 ~ /vulkan|nvidia|ggml|llama/ {print $6}' /proc/$L/maps 2>/dev/null | sed 's|.*/||' | sort -u | tr '\n' ' ')"
  kill -USR1 $C; sleep 1.5; kill -USR2 $C
  for i in $(seq 1 180); do grep -q 'dictation: audio_s' "$D/cadent-rs.log" 2>/dev/null && break; sleep 1; done
  said 'download: \|cleanup\|dictation: text\|outcome=' 260 | sed 's/engine_ms=[0-9]* cleanup_ms=[0-9]* release_to_text_ms=[0-9]* inject_ms=[0-9]* //; s/ in [0-9]* ms//'
  grep -h -i 'vulkan\|failed to load\|load_backend' "$D"/*.log "$OUT/$NAME.log" 2>/dev/null | sed 's/^[0-9.]* //' | sort -u | cut -c1-200 | head -8
  "$PKG/cadent-rs" signal $C quit; sleep 3
  if [ ! -f "$S/models-llm/$MODEL" ] && [ -f "$D/models/llm/$MODEL" ]; then mkdir -p "$S/models-llm"; mv "$D/models/llm/$MODEL" "$S/models-llm/"; fi
  echo "left running: $(pgrep -f "$PKG/" | wc -l)"
}
run no-driver VK_DRIVER_FILES=/nonexistent/none.json VK_ICD_FILENAMES=/nonexistent/none.json
WRAP="bwrap --dev-bind / / --overlay-src /usr/lib --tmp-overlay /usr/lib $H/without.sh /usr/lib/libvulkan.so"
run no-loader-file A=1
echo "the machine's loader afterwards: $(ls /usr/lib/libvulkan.so.1* | tr '\n' ' ')"
