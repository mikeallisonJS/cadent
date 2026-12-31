#!/bin/sh
# usage: nest.sh linux/file-dialog.sh   "Choose a file…" on the Speech pane, answered inside the nested session:
#   the desktop's own dialog opens through the FileChooser portal, a file is named in its field and Open is pressed,
#   both through the dialog's accessibility actions (no key, no pointer), and config.json has the file.
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; H=$(dirname "$0"); O=$S/out/file-dialog; rm -rf "$O"; mkdir -p "$O"
PY=${CADENT_SYSTEM_PYTHON:-/usr/bin/python3}; EXE=${CADENT_SETTINGS:-$S/bin/cadent-settings}; DATA=${DATA:-$S/data-ui}
$PY $H/ui_data.py "$DATA"
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
/usr/lib/at-spi2-registryd >"$O/registryd.log" 2>&1 &
R=$!
mkdir -p "$DATA/models/llm"; : > "$DATA/models/llm/my model.gguf"
echo "config before: $(grep llm_model_path "$DATA/config.json")"
export QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1
CADENT_UI_NO_MIC=1 CADENT_UI_DO="llm_model_path,4," $EXE --data-dir "$DATA" --window settings --pane speech >"$O/window.log" 2>&1 &
W=$!
sleep ${OPEN_WAIT:-8}
echo "the dialog: $($PY $H/atspi_act.py tree xdg-desktop-portal-kde 2>/dev/null | sed -n 2p)"
echo "the window answers while it is open: $($PY $H/atspi.py $W 2>/dev/null | grep -c 'page tab ') tabs read"
$PY $H/atspi_act.py set xdg-desktop-portal-kde text "$DATA/models/llm/my model.gguf" "Name:" 2>/dev/null
sleep 1
$PY $H/atspi_act.py press xdg-desktop-portal-kde button Open 2>/dev/null
sleep 3
echo "config after: $(grep llm_model_path "$DATA/config.json")"
kill $W $R; wait $W 2>/dev/null
