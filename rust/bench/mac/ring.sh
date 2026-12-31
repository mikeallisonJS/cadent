#!/bin/sh
# usage: ring.sh <out-dir> [settings executable]   the focus ring on a button, a checkbox, a combo box, a text field, a list and the tabs, dark and light
# Each window opens on scratch data, not activated, moves its own focus on by a number of Tab stops inside its own
# process (CADENT_UI_TAB: no key is sent to the system, so it works under a locked screen), and writes down its own pixels.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; OUT=$1; EXE=${2:-$S/target/release/cadent-settings}; mkdir -p "$OUT"
shot() {
  env CADENT_DATA_DIR=$S/data-ui CADENT_UI_NO_MIC=1 CADENT_UI_NO_ACTIVATE=1 CADENT_UI_AT=60,60 CADENT_UI_QUIT_AFTER=2 CADENT_UI_LOOK=$4 \
    CADENT_UI_TAB=$3 CADENT_UI_SNAPSHOT="$OUT/$1-$4.png" "$EXE" --window settings --pane $2 2>/dev/null
}
for LOOK in dark light; do
  shot button general 2 $LOOK; shot checkbox general 3 $LOOK; shot combo general 4 $LOOK; shot tabs general 9 $LOOK
  shot list overrides 2 $LOOK; shot field overrides 3 $LOOK
done
ls "$OUT"
