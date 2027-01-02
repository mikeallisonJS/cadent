#!/bin/sh
# usage: pstore.sh list | show TABLE | lookup TABLE ID | allow APP | delete TABLE ID APP   the session's portal permission store
P="org.freedesktop.impl.portal.PermissionStore /org/freedesktop/impl/portal/PermissionStore org.freedesktop.impl.portal.PermissionStore"
case $1 in
  show) busctl --user call $P List s "$2";;
  lookup) busctl --user call $P Lookup ss "$2" "$3";;
  allow) busctl --user call $P SetPermission sbssas kde-authorized true remote-desktop "$2" 1 yes;;
  delete) busctl --user call $P DeletePermission sss "$2" "$3" "$4";;
esac
