#!/bin/sh
# usage: nest.sh linux/smoke.sh <cadent executable> <name>   one package, run in place inside the nested session on scratch data:
#   the resident process finds its worker and its windows, fetches the small speech model if it is not there, dictates a clip,
#   opens its windows, is started a second time, and leaves nothing running. Nothing is inserted anywhere (CADENT_ONLY_APP).
# X11=1 runs it as an X client of a private Xwayland inside the nested session instead.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; H=$(dirname "$0"); EXE=$1; NAME=$2; O=$S/out/smoke-$NAME; DATA=${DATA:-$S/data-pkg}
rm -rf "$O"; mkdir -p "$O" "$DATA"; rm -f "$DATA/cadent-rs.log" "$DATA/cadent-settings.log"
[ -f "$DATA/config.json" ] || printf '{\n  "stt_model": "parakeet-tdt_ctc-110m",\n  "stt_device": "cpu",\n  "setup_complete": true\n}\n' > "$DATA/config.json"
if [ -n "$X11" ]; then
  Xwayland :${XDISPLAY:-79} -shm -geometry 1600x1000 -noreset -ac >"$O/xwayland.log" 2>&1 &
  X=$!; sleep 2
  export DISPLAY=:${XDISPLAY:-79} XDG_SESSION_TYPE=x11; unset WAYLAND_DISPLAY
fi
export CADENT_DATA_DIR="$DATA" CADENT_TEST_SIGNALS=1 CADENT_LOG_TEXT=1 CADENT_FAKE_MIC="$S/clips/jfk.wav" CADENT_ONLY_APP=nothing-at-all CADENT_UI_NO_MIC=1
tree() { ps -eo pid,ppid,args | awk -v root=$C 'NR>1{parent[$1]=$2; line[$1]=$0} END{for (p in parent) {q=p; while (q!=root && q in parent) q=parent[q]; if (q==root) print line[p]}}' | cut -c1-150; }
"$EXE" >"$O/cadent.log" 2>&1 &
C=$!
for i in $(seq 1 ${FETCH_WAIT:-900}); do grep -q 'ready in [0-9]* ms' "$DATA/cadent-rs.log" 2>/dev/null && break; sleep 1; done
echo "--- ready after ${i}s; models:"; ls -l "$DATA/models/transcribe-cpp/" 2>&1 | awk 'NR>1{print $5, $9}'
echo "--- the tree:"; tree
echo "--- memory, resident: $($H/mem.sh $C)"
kill -USR1 $C; sleep 1.5; kill -USR2 $C; sleep ${DICTATE_WAIT:-25}
echo "--- settings by the tray's stand-in signal"; kill -XCPU $C; sleep 4; tree | grep cadent-settings
echo "--- a second launch"; "$EXE"; sleep 3; echo "windows now: $(tree | grep -c cadent-settings)"
echo "--- history by signal"; kill -VTALRM $C; sleep 4; tree | grep cadent-settings
W=$(tree | awk '/cadent-settings/{print $1; exit}'); [ -n "$W" ] && echo "--- memory, a window: $($H/mem.sh $W)"
ROOT=$(dirname "$(readlink /proc/$C/exe)"); echo "--- the resident's executable: $(readlink /proc/$C/exe)"
echo "--- llama-server: $("$ROOT/llama-server/llama-server" --version 2>&1 | head -2 | tr '\n' ' ')"
echo "--- quit"; "$EXE" signal $C quit; sleep 3
echo "left running: $(pgrep -f "^$ROOT/" | tr '\n' ' ')"; grep -c "$(dirname "$ROOT")" /proc/mounts | sed 's/^/still mounted: /'
[ -n "$X" ] && kill $X 2>/dev/null
echo "--- resident log"; grep -v 'pill:' "$DATA/cadent-rs.log" | tail -${LOG_LINES:-45}
echo "--- launcher entry"; ls "$XDG_DATA_HOME/applications/" 2>&1; grep -h 'Exec=\|X-KDE' "$XDG_DATA_HOME"/applications/*.desktop 2>/dev/null
