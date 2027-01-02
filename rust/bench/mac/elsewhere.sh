#!/bin/sh
# usage: elsewhere.sh <out.png>   the Vocabulary page while another program edits vocabulary.json
# The settings window opens on a scratch data directory, not activated. One second later this script writes a term
# into the file; the window writes down its own pixels two seconds after that. No input is sent to the window.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; D=$S/data-elsewhere; OUT=${1:-$S/ui/elsewhere.png}; mkdir -p $D
printf '{"setup_complete": true}\n' > $D/config.json
printf '{"terms": ["Kubernetes"]}\n' > $D/vocabulary.json
env CADENT_DATA_DIR=$D CADENT_UI_NO_MIC=1 CADENT_UI_NO_ACTIVATE=1 CADENT_UI_AT=60,60 CADENT_UI_QUIT_AFTER=5 \
  CADENT_UI_SNAPSHOT=$OUT CADENT_UI_SNAPSHOT_AFTER_MS=3000 $S/target/release/cadent-settings --window settings --pane vocabulary &
sleep 1
printf '{"terms": ["Kubernetes", "Written Elsewhere"]}\n' > $D/vocabulary.json
wait
echo "the file was edited 1 s after the window opened; its picture, taken 2 s later: $OUT"
