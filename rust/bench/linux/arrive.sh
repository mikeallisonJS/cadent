#!/bin/sh
# usage: [QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1] nest.sh linux/arrive.sh   the first start bringing settings, words and history across from a made-up Cadent
#   folder, end to end, inside the nested session and on scratch data. The Linux twin of bench/win/arrive.ps1.
#   The folder to bring from is made by today's storage code (bench/todays_folder.py), never today's real folder, and
#   given what only a Linux install writes: a microphone as PortAudio names it, the CUDA runtime, paste as the method,
#   a rule for a desktop id. The app runs on a data folder of its own, where it looks for nothing of today's unless
#   CADENT_BRING_OVER_FROM names a folder. Models are put in place beforehand, under the names the settings ask for,
#   so that nothing is downloaded. Nothing is inserted anywhere (CADENT_ONLY_APP).
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; H=$(dirname "$0"); BIN=${CADENT_BIN:-$S/bin}; c=$BIN/cadent
REPO=$(cd "$H/../../.." && pwd); PY=${CADENT_PY:-$REPO/.venv/bin/python}
SPEECH=${CADENT_SPEECH_MODEL:-$S/d/x11/models/transcribe-cpp/parakeet-tdt-0.6b-v2-Q4_K_M.gguf}
LLM=${CADENT_CLEANUP_MODEL:-$S/d/clean/models/llm/Qwen3-4B-Instruct-2507-Q4_K_M.gguf}
fresh() { case "$1" in *scratch*) rm -rf "$1";; *) echo "not scratch: $1"; exit 2;; esac; }
hashed() { (cd "$1" && find . -type f | sort | xargs sha256sum); }
said() { grep -h "$2" "$S/data-$1/cadent-rs.log" 2>/dev/null | sed 's/^[0-9.]* //' | cut -c1-330; }
start() { d=$1; shift; env CADENT_DATA_DIR="${S:?}/data-${d:?no scratch data folder named}" CADENT_TEST_SIGNALS=1 CADENT_ONLY_APP=__none__ CADENT_UI_NO_MIC=1 \
  CADENT_IDLE_UNLOAD_S=3600 CADENT_FAKE_MIC="$S/clips/c03.wav" ${CADENT_LLAMA_SERVER:+CADENT_LLAMA_SERVER=$CADENT_LLAMA_SERVER} "$@" "$c" >"$S/arrive-$d.out" 2>&1 & C=$!; }
OLD=$S/todays-folder-arrive; fresh "$OLD"
(cd "$REPO" && env -u WAYLAND_DISPLAY -u DISPLAY -u DBUS_SESSION_BUS_ADDRESS XDG_SESSION_TYPE=tty "$PY" rust/bench/todays_folder.py "$OLD" >/dev/null) || exit 1
"$PY" -I - "$OLD/config.json" <<'PYEOF'
import json, sys
raw = json.load(open(sys.argv[1]))
raw.update(input_device="HDA Intel PCH: ALC898 Analog (hw:0,0)", stt_engine="parakeet", stt_model="parakeet-tdt-0.6b-v2",
           stt_device="cuda", injection_method="clipboard", paused=True)
raw["app_overrides"].append({"process": "org.kde.konsole", "strategy": "clipboard", "paste_chord": "ctrl+shift+v"})
json.dump(raw, open(sys.argv[1], "w"), indent=2)
PYEOF
hashed "$OLD" > "$S/arrive-before.sha"
dbus-monitor --session "type='method_call',interface='org.freedesktop.Notifications',member='Notify'" >"$S/arrive-notify.txt" 2>&1 &
M=$!
echo "== a first start, with a folder of Cadent's to bring from"
fresh "$S/data-arrive"; mkdir -p "$S/data-arrive/models/transcribe-cpp" "$S/data-arrive/models/llm"
ln "$SPEECH" "$S/data-arrive/models/transcribe-cpp/"; ln "$LLM" "$S/data-arrive/models/llm/Qwen3-1.7B-Q4_K_M.gguf"
start arrive CADENT_BRING_OVER_FROM="$OLD"
n=0; while ! said arrive 'cleanup: ready' | grep -q . && [ $n -lt 200 ]; do sleep 0.3; n=$((n+1)); done
"$c" signal $C down; sleep 0.4; "$c" signal $C up; sleep 8
said arrive 'first start\|notice\|window: \|permission\|speech: .* on \|cleanup: ready\|dictation: ' | sed 's/^/  /'
echo "  the tray's menu offers Ask my desktop: $(/usr/bin/python3 "$H/../tray_menu.py" org.kde.StatusNotifierItem-$C-1 2>/dev/null | grep -c 'Ask my desktop')"
if [ -n "$QT_LINUX_ACCESSIBILITY_ALWAYS_ON" ]; then
  busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true; /usr/lib/at-spi2-registryd >/dev/null 2>&1 &
  R=$!; kill -XCPU $C; sleep 5
  echo "  the window's banner: $(/usr/bin/python3 "$H/atspi.py" "$(pgrep -P $C -f cadent-settings | tail -1)" 2>/dev/null | grep -i -B1 'ask my desktop' | sed 's/^ *//; s/ \[.*//' | tr '\n' ' ' | cut -c1-300)"
  /usr/bin/python3 "$H/atspi_act.py" press cadent-settings 'page tab' About >/dev/null 2>&1; sleep 2
  echo "  the About page: $(/usr/bin/python3 "$H/atspi.py" "$(pgrep -P $C -f cadent-settings | tail -1)" 2>/dev/null | grep 'Brought from Cadent\|brought-over' | sed 's/^ *//; s/ \[.*//' | tr '\n' ' ' | cut -c1-420)"
  kill $R
fi
"$c" signal $C quit; sleep 3
echo "  files here now: $(ls "$S/data-arrive" | tr '\n' ' ')"
"$PY" -I - "$S/data-arrive" <<'PYEOF'
import json, sys
cfg = json.load(open(sys.argv[1] + "/config.json")); mark = json.load(open(sys.argv[1] + "/brought-over.json"))
keys = ["hotkey", "stt_model", "stt_engine", "stt_device", "input_device", "injection_method", "cleanup_mode", "setup_complete", "autostart", "paused", "theme"]
print("  " + " ".join(f"{k}={cfg.get(k)!r}" for k in keys) + f" overrides={[o['process'] for o in cfg.get('app_overrides', [])]}")
print("  llm_model_path=" + str(cfg.get("llm_model_path")))
print("  the marker: brought=" + json.dumps(mark["brought"]) + " changed=" + json.dumps(mark["changed"]) + " rolled_back=" + json.dumps(mark["rolled_back"]))
PYEOF
echo "  login entries written: $(ls "$XDG_CONFIG_HOME/autostart" 2>/dev/null | wc -l)"
echo "  notices sent to the desktop: $(grep -c 'member=Notify' "$S/arrive-notify.txt"); the longest body is $(grep -A5 'member=Notify' "$S/arrive-notify.txt" | grep 'string "' | awk '{ if (length($0) > m) m = length($0) } END { print m - 11 }') characters"
echo "== a second start of the same folder, with one setting changed by hand in between"
sed -i 's/"hotkey": "[^"]*"/"hotkey": "<ctrl>+<alt>+f8"/' "$S/data-arrive/config.json"
: > "$S/data-arrive/cadent-rs.log"
start arrive CADENT_BRING_OVER_FROM="$OLD"; sleep 6; "$c" signal $C quit; sleep 3
echo "  'first start' lines in its log: $(said arrive 'first start' | wc -l); hotkey afterwards: $(grep -o '"hotkey": "[^"]*"' "$S/data-arrive/config.json")"
echo "== a first start on an empty scratch folder with no folder named to bring from"
fresh "$S/data-arrive-none"; mkdir -p "$S/data-arrive-none"
start arrive-none; sleep 6; "$c" signal $C quit; sleep 3
echo "  'first start' lines: $(said arrive-none 'first start' | wc -l); marker written: $(ls "$S/data-arrive-none" | grep -c brought-over); $(said arrive-none 'window: ' | tr '\n' ';')"
kill $M 2>/dev/null
hashed "$OLD" | cmp -s - "$S/arrive-before.sha" && echo "== Cadent's folder afterwards: every file hashes as before ($(wc -l < "$S/arrive-before.sha") files)" || echo "== Cadent's folder afterwards: CHANGED"
echo "left running: $(pgrep -x 'cadent|cadent-speech|cadent-settings|llama-server' | wc -l)"
