#!/bin/sh
# usage: mem.sh <pid>   sums smaps_rollup over the process tree (KiB)
tree() { echo $1; for c in $(pgrep -P $1 2>/dev/null); do tree $c; done; }
for p in $(tree $1); do
  [ -r /proc/$p/smaps_rollup ] && awk -v p=$p -v c="$(cat /proc/$p/comm)" '/^Rss:/{r=$2}/^Pss:/{s=$2}/^Pss_Anon:/{a=$2}/^Pss_File:/{f=$2}END{printf "%s %s %d %d %d %d\n",p,c,r,s,a,f}' /proc/$p/smaps_rollup
done | awk '{printf "  pid=%s comm=%s Rss=%.1f Pss=%.1f Pss_Anon=%.1f Pss_File=%.1f MiB\n",$1,$2,$3/1024,$4/1024,$5/1024,$6/1024; r+=$3;s+=$4;a+=$5;f+=$6;n++}END{printf "TREE procs=%d Rss=%.1f Pss=%.1f Pss_Anon=%.1f Pss_File=%.1f MiB\n",n,r/1024,s/1024,a/1024,f/1024}'
