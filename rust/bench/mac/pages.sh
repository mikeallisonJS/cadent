#!/bin/sh
# usage: pages.sh <out-dir> [looks]   every page of Cadent's three windows on scratch data: its own pixels, its tree, memory, time to a window
# Needs data-ui under CADENT_SCRATCH (a config.json, and a history.db with a few rows) and the repo's Python environment for pyobjc.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; H=$(dirname "$0"); OUT=$1; LOOKS=${2:-"dark light"}
PY=${CADENT_PYTHON:-$S/venv-cadent/bin/python}; EXE=${CADENT_SETTINGS:-$S/target/release/cadent-settings}
mkdir -p "$OUT/ax"
page() {
  NAME=$1; WINDOW=$2; PANE=$3; DO=$4; STEP=$5
  for LOOK in $LOOKS; do
    AX=""; [ "$LOOK" = dark ] && AX="$OUT/ax/$NAME-ax.txt"
    $PY $H/ui.py $EXE $S/data-ui --window $WINDOW ${PANE:+--pane $PANE} --look $LOOK --do "$DO" --step "$STEP" --png "$OUT/$NAME-$LOOK.png" ${AX:+--ax $AX} | sed "s/^/$NAME: /"
  done
}
page general settings general
page hotkeys settings hotkeys
page speech settings speech
page vocabulary settings vocabulary
page overrides settings overrides
page history-pane settings history
page about settings about
page move-overlay settings general "overlay_move,0,"
page history history ""
page history-detail history "" "rows,0,;rows.open,0,"
page history-delete-all history "" "delete.all,0,"
page wizard-1-welcome wizard "" "" 0
page wizard-2-basics wizard "" "" 1
page wizard-3-model wizard "" "" 2
page wizard-4-hotkey wizard "" "" 3
page wizard-5-done wizard "" "" 4
page wizard-permission wizard "" "" permission
