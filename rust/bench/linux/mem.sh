#!/bin/sh
# usage: mem.sh <pid>   one line of /proc/<pid>/smaps_rollup in MiB: resident, proportional, private, anonymous
awk '/^Rss:/{r=$2} /^Pss:/{p=$2} /^Private_Clean:/{c=$2} /^Private_Dirty:/{d=$2} /^Anonymous:/{a=$2}
     END{printf "rss %.1f pss %.1f private %.1f anonymous %.1f MiB\n", r/1024, p/1024, (c+d)/1024, a/1024}' /proc/$1/smaps_rollup
