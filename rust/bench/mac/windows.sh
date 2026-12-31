#!/bin/sh
# usage: windows.sh   the resident process and its windows together on macOS, with no input sent
# The tray's commands are raised by their stand-in signals and by starting Cadent a second time. A window opened by the
# resident process inherits its environment, so it comes up without being activated, acts once on opening (CADENT_UI_DO),
# and closes itself. Needs data-ui under CADENT_SCRATCH and cadent-settings beside cadent.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0"); D=$S/data-ui; B=$S/target/release
said() { sed -E 's/^[0-9.]+ //' $D/run.log | grep -E "$1" | tail -${2:-1} | cut -c1-200; }
stamp() { grep -E "$1" $D/run.log | tail -1 | cut -d' ' -f1; }
mem() { python3 -I $H/mem.py $1 | grep -E "$2" | sed -E 's/ cpu=.*//'; }
windows() { pgrep -f "cadent-settings.*--linked" | wc -l | tr -d ' '; }
grep -q '"injection_method": "notify-only"' $D/config.json || { echo "$D/config.json must be notify-only"; exit 2; }
mkdir -p $D/models; ln -sfn $S/models/transcribe-cpp $D/models/transcribe-cpp
: > $D/run.log
PID=$(env CADENT_UI_NO_ACTIVATE=1 CADENT_UI_NO_MIC=1 CADENT_UI_AT=60,60 CADENT_UI_QUIT_AFTER=6 CADENT_UI_DO="show_overlay,0," $H/start.sh ui 03 CADENT_IDLE_UNLOAD_S=5)
until grep -q "ready in" $D/run.log; do sleep 0.1; done; sleep 12
echo "== the resident process, idle, before any window"; mem $PID "release/cadent|cadent foot"
echo "== Settings… from the tray's stand-in"
BEFORE=$(grep -o '"show_overlay": [a-z]*' $D/config.json)
kill -XCPU $PID; sleep 2.5
echo "   windows open: $(windows)"; mem $PID "cadent"
echo "   from the command to the window saying it is shown: $(awk -v a=$(stamp 'window: settings opening') -v b=$(stamp 'window: settings shown') 'BEGIN{printf "%.0f ms", (b-a)*1000}')"
echo "   the window unticked the overlay box as it opened: config.json had $BEFORE, has $(grep -o '"show_overlay": [a-z]*' $D/config.json)"
echo "== starting Cadent a second time while the window is open"
SECOND=$($H/start.sh ui 03); sleep 1.2; said "window: settings raised|already running" 2; echo "   windows open: $(windows)"
sleep 4; echo "== after the window closed itself"; said "window: settings closed"; echo "   windows open: $(windows)"; mem $PID "cadent"
echo "== History… from the tray's stand-in"
kill -VTALRM $PID; sleep 2.5; echo "   windows open: $(windows)"; mem $PID "cadent-settings"; said "window: history (opening|shown)" 2; sleep 5
echo "== Finish setup… from the tray's stand-in: the wizard"
kill -PROF $PID; sleep 2.5; echo "   windows open: $(windows)"; mem $PID "cadent-settings"; said "window: wizard (opening|shown)" 2
echo "== quitting Cadent with the wizard still open"
kill -TERM $PID; sleep 2.5; echo "   windows open: $(windows); left running: $(ps -axo command | grep -E 'release/cadent' | grep "$S" | grep -v grep | wc -l | tr -d ' ')"
python3 - "$D/config.json" <<'P'
import json, sys
path = sys.argv[1]; config = json.load(open(path)); config["show_overlay"] = True; json.dump(config, open(path, "w"), indent=2)
P
