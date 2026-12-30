#!/bin/sh
# usage: gpu.sh   the graphics driver's memory in use and the wired pages, system-wide (MiB)
ioreg -r -d 1 -w 0 -c IOAccelerator | grep -o '"In use system memory"=[0-9]*' | awk -F= '{printf "gpu_in_use=%.0f ", $2/1048576}'
vm_stat | awk '/page size of/{p=$8} /Pages wired down/{gsub("\\.","",$4); printf "wired=%.0f MiB\n", $4*p/1048576}'
