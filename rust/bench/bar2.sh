#!/bin/sh
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; N=$S/nest
for dev in auto cpu; do
  python3 -I -c "
import json,sys
d=json.load(open(sys.argv[1])); d['injection_method']='type'; d['stt_device']=sys.argv[2]; json.dump(d,open(sys.argv[1],'w'),indent=2)
" $N/datax11/Cadent/config.json $dev
  for clip in c03 c11 c22; do
    CLIP=$clip REPEAT="2 3 4 5 6 7" GAP=4 WARM=14 timeout 300 $(dirname "$0")/nest.sh $(dirname "$0")/nest-x11.sh bar2 >/dev/null 2>&1
    echo "== device=$dev clip=$clip load=$(cut -d' ' -f1 /proc/loadavg)"
    grep -E "speech:|dictation: audio" $N/out-x11-bar2/cadent.log | sed -E 's/^[0-9.]+ INFO //; s/ level=[0-9.]+//; s/ app=.*//' 
  done
done
