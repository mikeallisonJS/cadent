#!/bin/sh
# usage: engine.sh   the engine alone, back to back, through the seam and the worker
S=${CADENT_SCRATCH:-$HOME/bench-agentx}; B=$S/target/release/cadent-speech; C=$S/audio
CADENT_DATA_DIR=$S/data-none; export CADENT_DATA_DIR
M=$S/models/transcribe-cpp/parakeet-tdt-0.6b-v2-Q4_K_M.gguf
for r in gpu cpu; do
  echo "== $r load=$(sysctl -n vm.loadavg)"
  $B bench --model $M --rung $r --clips $C/03.wav,$C/05.wav,$C/07.wav --runs 7 2>&1 | sed 's/ text=.*//'
done
