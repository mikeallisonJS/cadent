#!/bin/sh
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; B=$S/bin/cadent-speech; M=$S/xdg/data/Cadent/models/transcribe-cpp; C=$S/clips
for m in parakeet-tdt-0.6b-v2-Q4_K_M.gguf parakeet-tdt_ctc-110m-Q8_0.gguf; do
  for r in cpu gpu; do
    echo "== $m $r load=$(cut -d' ' -f1-3 /proc/loadavg)"
    $B bench --model $M/$m --rung $r --clips $C/c03.wav,$C/c11.wav,$C/c22.wav --runs 7 2>&1 | sed 's/ text=.*//'
  done
done
echo "== second pass gpu (shader cache warm)"
for m in parakeet-tdt-0.6b-v2-Q4_K_M.gguf parakeet-tdt_ctc-110m-Q8_0.gguf; do
  $B bench --model $M/$m --rung gpu --clips $C/c03.wav,$C/c11.wav,$C/c22.wav --runs 7 2>&1 | sed 's/ text=.*//'
done
