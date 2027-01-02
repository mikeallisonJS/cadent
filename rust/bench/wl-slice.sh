#!/bin/sh
# Runs inside nest.sh: the Wayland tier's focused app, a per-app override, the cleanup chord through the portal, and notifications.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; N=$S/nest; PY=${CADENT_PY:-python3}; D=${DATA:-$S/d/wl}; c=$S/bin/cadent; here=$(dirname "$0")
OUT=$N/out-wl-slice; rm -rf $OUT; mkdir -p $OUT
store() { busctl --user call org.freedesktop.impl.portal.PermissionStore /org/freedesktop/impl/portal/PermissionStore org.freedesktop.impl.portal.PermissionStore SetPermission sbssas kde-authorized true remote-desktop "$1" 1 yes; }
store com.mikeallisonjs.cadent.testdriver
dbus-monitor --session "interface='org.freedesktop.Notifications',member='Notify'" >$OUT/notify.txt 2>&1 &
M=$!
QT_QPA_PLATFORM=wayland $PY $here/text_target.py $OUT/target.jsonl "clipboard before dictation" >$OUT/target.log 2>&1 &
H=$!; sleep 3
press() { CADENT_APP_ID=com.mikeallisonjs.cadent.testdriver $c press-keys "$1" $2 2>&1 | tail -1; }
CADENT_LOG_SHORTCUTS=1 CADENT_DATA_DIR=$D CADENT_LOG_TEXT=1 CADENT_FAKE_MIC=$S/clips/c03.wav CADENT_LLAMA_SERVER=$S/llama-server/llama-server $c >$OUT/cadent.log 2>&1 &
C=$!; sleep 8
echo "== 1. a dictation into the target, pasted (no override)"; press "<ctrl>+space" 1500; sleep 3
echo "== 2. an override for the target's app id: type it"; kill -TERM $C; sleep 2
sed -i 's/"app_overrides": \[\]/"app_overrides": [{"process": "cadent-test-target", "strategy": "type"}]/' $D/config.json
CADENT_LOG_SHORTCUTS=1 CADENT_DATA_DIR=$D CADENT_LOG_TEXT=1 CADENT_FAKE_MIC=$S/clips/c03.wav CADENT_LLAMA_SERVER=$S/llama-server/llama-server $c >>$OUT/cadent.log 2>&1 &
C=$!; sleep 8; press "<ctrl>+space" 1500; sleep 3
sed -i 's/"app_overrides": \[.*\]/"app_overrides": []/' $D/config.json
echo "== 3. the cleanup chord through the portal: tap on, dictate, tap off"; press "<ctrl>+<cmd>+c" 120
n=0; while ! grep -q 'cleanup: ready' $OUT/cadent.log && [ $n -lt 150 ]; do sleep 0.2; n=$((n+1)); done; sleep 1
echo "   children: $(for p in $(pgrep -P $C); do cat /proc/$p/comm; done | tr '\n' ' ')"
press "<ctrl>+space" 1500; sleep 5; press "<ctrl>+<cmd>+c" 120; sleep 2
echo "   children after the second tap: $(for p in $(pgrep -P $C); do cat /proc/$p/comm; done | tr '\n' ' ')"
kill -TERM $C; sleep 2; kill $H $M 2>/dev/null
sed -i 's/"cleanup_mode": true/"cleanup_mode": false/' $D/config.json
echo "== log"; grep -E "focused app|dictation: |cleanup|ctivated|notice|no desktop|WARN" $OUT/cadent.log | cut -c16-250
echo "== target"; grep -c "kind\": \"text" $OUT/target.jsonl; grep "kind\": \"text" $OUT/target.jsonl | tail -1 | cut -c1-260
echo "== notifications asked of the desktop: $(grep -c 'member=Notify' $OUT/notify.txt)"; grep -A6 'member=Notify' $OUT/notify.txt | grep 'string "' | sed -n '1,12p' | cut -c1-140
echo "   left running: $(pgrep -x 'cadent|cadent-speech|llama-server' | wc -l)"
