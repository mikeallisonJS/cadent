#!/bin/sh
# release to text through the real XRecord hotkey on the private X server: 8 dictations per clip, the first dropped, median of 7
S=${CADENT_SCRATCH:-$HOME/cadent-rs-scratch}; N=$S/nest; D=$S/d/x11
for dev in auto cpu; do
  sed -i "s/\"stt_device\": \"[a-z]*\"/\"stt_device\": \"$dev\"/" $D/config.json
  for clip in c03 c11 c22; do
    CLIP=$clip REPEAT="2 3 4 5 6 7 8" GAP=4 WARM=12 timeout 300 $(dirname "$0")/nest.sh $(dirname "$0")/nest-x11.sh bar2 >/dev/null 2>&1
    echo "== device=$dev clip=$clip $(grep -o 'on [A-Za-z0-9]* ([^)]*)' $N/out-x11-bar2/cadent.log | head -1)"
    grep -o "release_to_text_ms=[0-9]*" $N/out-x11-bar2/cadent.log | cut -d= -f2 | tail -n +2 | sort -n | awk '{a[NR]=$1} END{printf "   n=%d median=%d min=%d max=%d ms\n", NR, a[int((NR+1)/2)], a[1], a[NR]}'
    grep -o "inject_ms=[0-9]*" $N/out-x11-bar2/cadent.log | cut -d= -f2 | sort -n | awk '{a[NR]=$1} END{printf "   inject median=%d ms\n", a[int((NR+1)/2)]}'
  done
done
sed -i "s/\"stt_device\": \"[a-z]*\"/\"stt_device\": \"auto\"/" $D/config.json
