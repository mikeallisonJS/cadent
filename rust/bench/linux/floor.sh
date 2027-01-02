#!/bin/sh
# usage: QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1 nest.sh linux/floor.sh   "Cleanup must keep at least", end to end: a clip
#   whose cleanup comes back shorter than the floor allows is dictated with the floor as it ships, the control is read
#   and set to 40 in the settings window through AT-SPI (no key and no pointer), and the same process dictates again.
#   The Linux twin of bench/win/guard.ps1. Scratch data, nothing inserted (CADENT_ONLY_APP), nothing downloaded: the
#   speech and cleanup models are linked from where an earlier run's downloader put them.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; H=$(dirname "$0"); BIN=${CADENT_BIN:-$S/bin}; c=$BIN/cadent; D=$S/data-floor
PY=${CADENT_SYSTEM_PYTHON:-/usr/bin/python3}; CLIP=${CADENT_CLIP:-$S/clips/c22.wav}; NAME='Cleanup must keep at least'
SPEECH=${CADENT_SPEECH_MODEL:-$S/d/x11/models/transcribe-cpp/parakeet-tdt-0.6b-v2-Q4_K_M.gguf}
LLM=${CADENT_CLEANUP_MODEL:-$S/d/clean/models/llm/Qwen3-4B-Instruct-2507-Q4_K_M.gguf}
case "$D" in *scratch*) rm -rf "$D";; *) echo "not scratch: $D"; exit 2;; esac
mkdir -p "$D/models/transcribe-cpp" "$D/models/llm"; ln "$SPEECH" "$D/models/transcribe-cpp/"; ln "$LLM" "$D/models/llm/"
printf '{ "stt_engine": "parakeet", "stt_model": "parakeet-tdt-0.6b-v2", "setup_complete": true, "cleanup_mode": true, "llm_model_path": "%s" }\n' "$D/models/llm/$(basename "$LLM")" > "$D/config.json"
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
/usr/lib/at-spi2-registryd >/dev/null 2>&1 &
R=$!
said() { sed -n "$(($1 + 1)),\$p" "$D/cadent-rs.log" | grep 'cleanup: ready\|set aside\|dictation: text' | sed 's/^[0-9.]* //; s/ in [0-9]* ms//' | cut -c1-330 | sed 's/^/  /'; }
dictate() { "$c" signal $C down; sleep 0.4; "$c" signal $C up; sleep ${CADENT_WAIT:-12}; }
floor() { grep -o '"cleanup_min_kept": [0-9.]*' "$D/config.json" || echo "not in config.json: the default"; }
env CADENT_DATA_DIR="${D:?no scratch data folder named}" CADENT_TEST_SIGNALS=1 CADENT_LOG_TEXT=1 CADENT_ONLY_APP=__none__ CADENT_UI_NO_MIC=1 CADENT_NO_TOASTS=1 \
  CADENT_IDLE_UNLOAD_S=3600 CADENT_FAKE_MIC="$CLIP" CADENT_UI_DO='nav,2,' ${CADENT_LLAMA_SERVER:+CADENT_LLAMA_SERVER=$CADENT_LLAMA_SERVER} "$c" >"$S/floor.out" 2>&1 &
C=$!
n=0; while ! grep -q 'cleanup: ready' "$D/cadent-rs.log" 2>/dev/null && [ $n -lt 300 ]; do sleep 0.3; n=$((n+1)); done
echo "== with the floor as it ships ($(floor))"; dictate; said 0
MARK=$(wc -l < "$D/cadent-rs.log"); kill -XCPU $C; sleep 5; W=$(pgrep -P $C -f cadent-settings | tail -1)
echo "== the control, as the accessibility tree has it"
"$PY" "$H/atspi.py" "$W" 2>/dev/null | grep "name='$NAME'" | sed 's/^ *//' | cut -c1-150 | sed 's/^/  /'
echo "  $("$PY" "$H/atspi_act.py" value cadent-settings 'spin button' "$NAME" 2>/dev/null | tail -1)"
echo "  $("$PY" "$H/atspi_act.py" value cadent-settings 'spin button' "$NAME" 40 2>/dev/null | head -1)"; sleep 2
echo "  $("$PY" "$H/atspi_act.py" value cadent-settings 'spin button' "$NAME" 2>/dev/null | tail -1)"
echo "== after the window set it ($(floor)), the same process (pid $C, $(ps -o etimes= -p $C | tr -d ' ') s old)"; dictate; said "$MARK"
"$c" signal $C quit; sleep 3; kill $R 2>/dev/null
echo "left running: $(pgrep -x 'cadent|cadent-speech|cadent-settings|llama-server' | wc -l)"
