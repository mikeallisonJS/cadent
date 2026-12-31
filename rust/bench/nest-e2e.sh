#!/bin/sh
# Runs inside nest.sh. $1 = phase name; extra env for cadent comes from the caller.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; N=$S/nest; PY=${CADENT_PY:-python3}
OUT=$N/out-$1; rm -rf $OUT; mkdir -p $OUT
store() { busctl --user call org.freedesktop.impl.portal.PermissionStore /org/freedesktop/impl/portal/PermissionStore org.freedesktop.impl.portal.PermissionStore SetPermission sbssas kde-authorized true remote-desktop "$1" 1 yes; }
store com.mikeallisonjs.cadent.testdriver
if [ -z "$NO_PREAUTH" ]; then store com.mikeallisonjs.cadent; else
  busctl --user call org.freedesktop.impl.portal.PermissionStore /org/freedesktop/impl/portal/PermissionStore org.freedesktop.impl.portal.PermissionStore DeletePermission sss kde-authorized remote-desktop com.mikeallisonjs.cadent
  echo "--- pre-authorisation removed; kde-authorized now:"; busctl --user call org.freedesktop.impl.portal.PermissionStore /org/freedesktop/impl/portal/PermissionStore org.freedesktop.impl.portal.PermissionStore Lookup ss kde-authorized remote-desktop | cut -c1-200
fi
QT_QPA_PLATFORM=wayland $PY $(dirname "$0")/text_target.py $OUT/target.jsonl "clipboard before dictation" >$OUT/harness.log 2>&1 &
H=$!
sleep 3
CADENT_DATA_DIR=${DATA:-$S/d/wl} CADENT_TEST_SIGNALS=1 CADENT_LOG_TEXT=1 CADENT_FAKE_MIC=$S/clips/${CLIP:-c03}.wav $S/bin/cadent >$OUT/cadent.log 2>&1 &
C=$!
if [ -n "$ACCEPT" ]; then
  sleep 5
  echo "--- driver presses Return to accept the bind dialog"
  CADENT_APP_ID=com.mikeallisonjs.cadent.testdriver $S/bin/cadent press-keys 0xff0d 60 2>&1 | tail -1
fi
sleep ${WARM:-14}
echo "--- kglobalaccel components"; busctl --user call org.kde.kglobalaccel /kglobalaccel org.kde.KGlobalAccel allComponents 2>&1 | tr ' ' '\n' | grep -i cadent
if [ -n "$KEYS" ]; then
  echo "--- driver presses $KEYS for ${HOLD_MS:-1500} ms"
  CADENT_APP_ID=com.mikeallisonjs.cadent.testdriver $S/bin/cadent press-keys "$KEYS" ${HOLD_MS:-1500} 2>&1 | tail -3
else
  kill -USR1 $C; sleep 1.5; kill -USR2 $C
fi
sleep ${AFTER:-4}
echo "--- token file"; ls -la ${DATA:-$S/d/wl}/portal-tokens.json 2>&1 | cut -c1-80
kill -TERM $C; sleep 1; kill $H 2>/dev/null
echo "--- cadent log"; cat $OUT/cadent.log; echo "--- kglobalshortcutsrc"; grep -A3 -i cadent $N/config/kglobalshortcutsrc 2>&1 | head -8
echo "--- target"; cat $OUT/target.jsonl
