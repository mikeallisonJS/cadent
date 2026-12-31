#!/bin/sh
# usage: nest.sh linux/desktop.sh <out-dir>   what the desktop's own settings do to an open window, as an X client of a
#   private Xwayland so that the X server can be asked for a picture at any moment.
#   With NEST_DESKTOP=GNOME the session says it is GNOME, the portal answers from the GTK backend, and the settings
#   changed are GNOME's own (gsettings, kept in the nest's scratch dconf): its text size, its high contrast, its
#   animations and its colour scheme. It is KWin underneath and no GNOME Shell, so it shows the settings reaching
#   the window and nothing about GNOME's windows. Without it the session is Plasma, and Plasma's are tried.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; H=$(dirname "$0"); OUT=$1; mkdir -p "$OUT"
PY=${CADENT_SYSTEM_PYTHON:-/usr/bin/python3}; EXE=${CADENT_SETTINGS:-$S/bin/cadent-settings}; DATA=${DATA:-$S/data-ui}
P="org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.Settings"
$PY $H/ui_data.py "$DATA"
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
/usr/lib/at-spi2-registryd >"$OUT/registryd.log" 2>&1 &
R=$!
Xwayland :${XDISPLAY:-78} -shm -geometry 1600x1000 -noreset -ac >"$OUT/xwayland.log" 2>&1 &
X=$!; sleep 2
appearance() { busctl --user call $P ReadAll as 1 org.freedesktop.appearance 2>&1 | grep -o '"contrast" u [0-9]\|"color-scheme" u [0-9]\|"reduced-motion" u [0-9]' | tr '\n' ' '; }
shot() { DISPLAY=:${XDISPLAY:-78} import -window root -crop 940x680+0+0 +repage "$OUT/$1.png"; }
title_height() { $PY - $W <<'PYEOF'
import sys, gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi
Atspi.init()
desktop = Atspi.get_desktop(0)
def walk(node):
    if node is None: return
    yield node
    for i in range(node.get_child_count()): yield from walk(node.get_child_at_index(i))
for i in range(desktop.get_child_count()):
    app = desktop.get_child_at_index(i)
    if app and app.get_process_id() == int(sys.argv[1]):
        for node in walk(app):
            if node.get_role_name() == "label" and node.get_name() == "General":
                box = node.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
                print(f"the page title is {box.height} pixels tall"); break
PYEOF
}
DISPLAY=:${XDISPLAY:-78} XDG_SESSION_TYPE=x11 WAYLAND_DISPLAY= CADENT_UI_NO_MIC=1 $EXE --data-dir "$DATA" --window settings --pane general >"$OUT/window.log" 2>&1 &
W=$!; sleep 4
echo "as opened: $(appearance); $(title_height)"; shot desktop-1-as-opened
if [ "${NEST_DESKTOP:-KDE}" = GNOME ]; then
  echo "gnome settings in the portal: $(busctl --user call $P ReadAll as 2 org.gnome.desktop.interface org.gnome.desktop.a11y.interface | grep -o '"text-scaling-factor" d [0-9.]*\|"high-contrast" b [a-z]*\|"enable-animations" b [a-z]*\|"color-scheme" s "[a-z-]*"' | tr '\n' ' ')"
  gsettings set org.gnome.desktop.interface text-scaling-factor 1.5; sleep 3
  echo "text size 1.5: $(title_height)"; shot desktop-2-gnome-text-1.5
  gsettings set org.gnome.desktop.interface text-scaling-factor 1.0; sleep 2
  gsettings set org.gnome.desktop.interface color-scheme prefer-dark; sleep 3; echo "prefer-dark: $(appearance)"; shot desktop-3-gnome-dark
  gsettings set org.gnome.desktop.a11y.interface high-contrast true; sleep 3; echo "high contrast: $(appearance)"; shot desktop-4-gnome-contrast-on-dark
  $PY $H/atspi.py $W 2>/dev/null | grep -i 'higher contrast' | sed 's/^ *//' | cut -c1-160
  gsettings set org.gnome.desktop.interface color-scheme prefer-light; sleep 3; echo "and light: $(appearance)"; shot desktop-5-gnome-contrast-on-light
  gsettings set org.gnome.desktop.a11y.interface high-contrast false; gsettings set org.gnome.desktop.interface enable-animations false; sleep 3
  echo "animations off: $(appearance) $(busctl --user call $P ReadAll as 1 org.gnome.desktop.interface | grep -o '"enable-animations" b [a-z]*')"
  gsettings reset org.gnome.desktop.interface enable-animations; gsettings reset org.gnome.desktop.interface color-scheme
else
  for try in "KDE frameContrast 1.0" "KDE contrast 10" "General ColorScheme BreezeHighContrast" "KDE highContrast true"; do
    set -- $try; kwriteconfig6 --file kdeglobals --group $1 --key $2 $3 --notify; sleep 2
    echo "kdeglobals [$1] $2=$3: $(appearance)"
  done
  rm -f "$XDG_CONFIG_HOME/kdeglobals"
fi
kill $W $R $X 2>/dev/null; wait $W 2>/dev/null
