#!/bin/sh
# usage: mic-chosen.sh   two holds of the stand-in hotkey on the real microphone, notify-only:
# one with the microphone chosen by its name, one with a name no device has.
# Needs the Microphone grant already given; it stops otherwise, so that it never raises the prompt.
# What the room said is not kept: the log lines that carry text are not printed and the scratch logs are emptied.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; B=$S/target/release/cadent; HERE=$(dirname "$0")
case "$($B permissions)" in *microphone=authorized*) ;; *) echo "the microphone grant is not authorized; nothing was done"; exit 1;; esac
D=$S/data-mic-chosen; mkdir -p $D/models; ln -sfn $S/models/transcribe-cpp $D/models/transcribe-cpp
for NAME in "$($B permissions | sed -E 's/.*input="([^"]*)".*/\1/')" "No Such Microphone"; do
  printf '{"stt_engine": "parakeet", "stt_model": "parakeet-tdt-0.6b-v2", "hotkey_mode": "hold", "injection_method": "notify-only", "setup_complete": true, "input_device": "%s"}\n' "$NAME" > $D/config.json
  : > $D/run.log
  PID=$($HERE/start.sh mic-chosen mic CADENT_IDLE_UNLOAD_S=3600)
  until grep -q -E "ready in|did not come up" $D/run.log; do sleep 0.1; done
  $HERE/dictate.sh $PID 1 2 1.5
  kill -TERM $PID; while kill -0 $PID 2>/dev/null; do sleep 0.1; done
  echo "input_device=\"$NAME\":"
  grep -E "audio:|dictation:" $D/run.log | sed -E 's/^[0-9.]+ //; s/text=.*//' | cut -c1-200 | sed 's/^/  /'
  : > $D/run.log; : > $D/cadent-rs.log
done
[ ! -f $D/history.json ] || : > $D/history.json
