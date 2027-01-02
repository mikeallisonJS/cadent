#!/bin/sh
# usage (inside nest.sh x11-run.sh): ends the speech worker from outside, then crashes it, and shows where the next load lands
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; c=$S/bin/cadent; L=$S/worker-death.log
CADENT_DATA_DIR=$S/d/x11 CADENT_TEST_SIGNALS=1 CADENT_ONLY_APP=__none__ CADENT_NO_TOASTS=1 CADENT_FAKE_MIC=$S/clips/c03.wav $c >$L 2>&1 &
C=$!; sleep 6
say() { $c signal $C down; sleep 0.4; $c signal $C up; sleep 4; }
say
for sig in TERM ABRT; do W=$(pgrep -P $C -x cadent-speech); echo "== SIG$sig to the speech worker ($W)"; kill -$sig $W; sleep 1; say; say; done
$c signal $C quit; sleep 1
grep -E "speech: |dictation: audio" $L | sed -E 's/^[0-9.]+ //; s/, load .*//; s/ cleanup_ms.*outcome/ outcome/; s/ detail.*//' | cut -c1-170
