#!/bin/sh
# usage: start.sh <data-name> <clip>|mic [NAME=value ...]   prints the pid
# Starts the prototype on a scratch data directory under CADENT_SCRATCH, with
# a clip as the microphone ("mic" opens the real one) and signals as the hotkey. It can insert nowhere:
# the config must be notify-only, and CADENT_ONLY_APP names the test window.
# Start at login is written under the scratch directory, never in ~/Library.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; D=$S/data-$1; CLIP=$2; shift 2
[ -f "$D/config.json" ] || { echo "no scratch data directory $D" >&2; exit 2; }
grep -q '"injection_method": "notify-only"' "$D/config.json" || { echo "$D/config.json must be notify-only" >&2; exit 2; }
MIC="CADENT_FAKE_MIC=$S/audio/$CLIP.wav"; [ "$CLIP" = mic ] && MIC="CADENT_REAL_MIC=1"
env CADENT_DATA_DIR="$D" "$MIC" CADENT_TEST_SIGNALS=1 CADENT_ONLY_APP=cadent CADENT_LAUNCH_AGENTS_DIR="$S/launch-agents" "$@" \
  "${CADENT_BIN:-$S/target/release/cadent}" ${CADENT_ARGS:-} >> "$D/run.log" 2>&1 &
echo $!
