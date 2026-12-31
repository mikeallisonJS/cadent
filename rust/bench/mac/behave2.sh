#!/bin/sh
# usage: behave2.sh   the cleanup child's life: it must end with the resident process however that ends
# Needs data-clean (cleanup on, notify-only) and llama-server under CADENT_SCRATCH/llama-dl.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0"); D=$S/data-clean
LLAMA=${CADENT_LLAMA_SERVER:-$(ls -d $S/llama-dl/llama-*/llama-server | tail -1)}
reports() { ls $HOME/Library/Logs/DiagnosticReports 2>/dev/null | grep -c -i -E '^(cadent|llama-server)'; }
left() { ps -axo pid,command | grep -E "llama-server --model|hold-leash|cadent-speech --worker|release/cadent$" | grep -v grep | grep -c "$S"; }
names() { ps -axo command | grep -E "llama-server --model|hold-leash|cadent-speech --worker|release/cadent$" | grep "$S" | grep -v grep | sed -E 's/.*\/(llama-server|cadent-speech|cadent)( (--model|--worker|hold-leash)).*/\1 \3/; s/.*release\/cadent$/cadent/' | sort | tr '\n' ',' ; }
up() { : > $D/run.log; PID=$($H/start.sh clean 03 CADENT_LLAMA_SERVER=$LLAMA CADENT_LOG_TEXT=1 CADENT_IDLE_UNLOAD_S=3600 "$@"); until grep -q "cleanup: ready" $D/run.log; do sleep 0.1; done; sleep 0.5; }
after() { sleep ${1:-2}; echo "   left running: $(left) [$(names)]  crash reports: $(reports)"; }
R0=$(reports); echo "crash reports named cadent or llama-server before: $R0"

echo "== up, with cleanup on"; up; echo "   running: [$(names)]"
$H/dictate.sh $PID 1 3 0.4; grep "dictation: audio" $D/run.log | tail -1 | sed -E 's/^[0-9.]+ INFO //; s/ level=[0-9.]+//; s/ app=.*//'

echo "== cleanup switched off from the tray's stand-in, then on again"
kill -WINCH $PID; sleep 1.5; echo "   after off: [$(names)]"
kill -WINCH $PID; sleep 0.3; until [ "$(grep -c 'cleanup: ready' $D/run.log)" -ge 2 ]; do sleep 0.1; done; echo "   after on: [$(names)]"

echo "== SIGTERM to the resident process (the tray's Quit takes the same arm of the loop)"
kill -TERM $PID; after

echo "== SIGKILL to the resident process, cleanup model loaded on Metal"
up; kill -KILL $PID; after

echo "== SIGKILL to the resident process in the middle of a cleanup"
up; kill -USR1 $PID; sleep 0.4; kill -USR2 $PID; sleep 0.25; kill -KILL $PID; after

echo "== SIGKILL to the leash holder alone, then to the resident process: the one case with nothing left to end the child"
up; ORPHAN=$(pgrep -P $PID -f "llama-server --model"); kill -KILL $(pgrep -P $PID -f "hold-leash"); sleep 1; echo "   running: [$(names)]"; kill -KILL $PID; after
kill -KILL $ORPHAN; sleep 1; echo "   the script ended the orphan itself: left running $(left)"

echo "== SIGKILL to llama-server; then a dictation"
up; kill -KILL $(pgrep -P $PID -f "llama-server --model"); sleep 1
$H/dictate.sh $PID 1 3 0.4; grep -E "WARN|cleanup:|notice|dictation: audio" $D/run.log | tail -4 | sed -E 's/^[0-9.]+ //; s/ level=[0-9.]+//; s/ app=.*//' | cut -c1-200
kill -TERM $PID; after
echo "crash reports named cadent or llama-server: $R0 before, $(reports) after"
