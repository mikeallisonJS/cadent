#!/bin/sh
# usage: behave3.sh   one Cadent at a time, a second launch asking the first to show itself, and Start at login in a scratch directory
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0"); D=$S/data-auto; A=$S/launch-agents
said() { sed -E 's/^[0-9.]+ //' $D/run.log | grep -E "$1" | tail -${2:-1} | cut -c1-200; }
: > $D/run.log; PID=$($H/start.sh auto 03 CADENT_IDLE_UNLOAD_S=3600); until grep -q "ready in" $D/run.log; do sleep 0.1; done
echo "== the lock: $(cat $D/cadent-rs.lock) is pid $PID"
echo "== a second launch on the same data directory"
SECOND=$($H/start.sh auto 03); sleep 1.5
ps -p $SECOND >/dev/null 2>&1 && echo "   the second copy is still running" || echo "   the second copy left"
said "already running|settings|window" 3
echo "== Start at login, switched on and off from the tray's stand-in, in $A"
ls $A 2>/dev/null | sed 's/^/   before: /'
kill -IO $PID; sleep 1; ls $A | sed 's/^/   on: /'; plutil -lint $A/*.plist | sed "s|$S|SCRATCH|; s/^/   /"; grep -A4 ProgramArguments $A/*.plist | sed "s|$S|SCRATCH|g; s/^/   /"
kill -IO $PID; sleep 1; echo "   off: $(ls $A | wc -l | tr -d ' ') files"
echo "   in ~/Library/LaunchAgents: $(ls $HOME/Library/LaunchAgents 2>/dev/null | grep -c -i cadent) files named cadent"
echo "== pause from the tray's stand-in, then a press"
kill -URG $PID; sleep 0.5; $H/dictate.sh $PID 1 1 0.4; said "dictation|pause|Paused" 2
kill -URG $PID; sleep 0.5
kill -TERM $PID; sleep 2
echo "== after it quit: a new launch takes the lock"
PID=$($H/start.sh auto 03); sleep 2; ps -p $PID >/dev/null && echo "   running as $PID, lock says $(cat $D/cadent-rs.lock)"; kill -TERM $PID; sleep 2
echo "   left running: $(ps -axo command | grep -E 'release/cadent$|cadent-speech --worker' | grep "$S" | grep -v grep | wc -l | tr -d ' ')"
