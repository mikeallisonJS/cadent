#!/bin/sh
# Runs inside nest.sh: leave KDE's bind dialog unanswered, start again, and ask the desktop to repair the keyless shortcut.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; N=$S/nest; D=$S/d/wl; c=$S/bin/cadent; OUT=$N/out-keyless; rm -rf $OUT; mkdir -p $OUT
busctl --user call org.freedesktop.impl.portal.PermissionStore /org/freedesktop/impl/portal/PermissionStore org.freedesktop.impl.portal.PermissionStore SetPermission sbssas kde-authorized true remote-desktop com.mikeallisonjs.cadent 1 yes
dbus-monitor --session "interface='org.freedesktop.Notifications',member='Notify'" >$OUT/notify.txt 2>&1 &
M=$!
echo "== 1. first start: ask, and leave the dialog unanswered"
CADENT_ASK_PERMISSION=1 CADENT_DATA_DIR=$D $c >$OUT/one.log 2>&1 & C=$!; sleep 7; kill -TERM $C; sleep 2
grep -i cadent -A4 $XDG_CONFIG_HOME/kglobalshortcutsrc | grep "dictate\|cleanup" | sed 's/^/   rc: /'
echo "== 2. second start: what the desktop lists, and what asking again does"
ps -eo pid,comm > $OUT/before.txt
CADENT_ASK_PERMISSION=1 CADENT_DATA_DIR=$D $c >$OUT/two.log 2>&1 & C=$!; sleep 8
ps -eo pid,comm > $OUT/after.txt
grep -E "shortcuts bound|no key|shortcut editor|permission|notice|WARN" $OUT/two.log | cut -c16-330
echo "   new processes since the request: $(diff $OUT/before.txt $OUT/after.txt | grep '^>' | awk '{print $3}' | sort -u | tr '\n' ' ')"
kill -TERM $C; sleep 1; kill $M 2>/dev/null
echo "   Cadent's notifications: $(grep -A4 'member=Notify' $OUT/notify.txt | grep -c 'has no key')"
