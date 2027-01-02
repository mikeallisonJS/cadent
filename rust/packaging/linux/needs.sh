#!/bin/sh
# usage: needs.sh <directory of files> [glibc floor]
# What each executable of a Linux package needs from the system to start, and the newest glibc any of them asks for.
# Fails where the speech worker is linked against the Vulkan loader, which a machine may not have, or where the floor
# is above the one named (ADR 0011 has 2.39, an ubuntu-24.04 runner's).
set -eu
APP=$1; FLOOR=${2:-}
worst=0
for exe in "$APP/cadent-rs" "$APP/cadent-speech" "$APP/cadent-settings" "$APP/llama-server/llama-server"; do
  needed=$(readelf -d "$exe" | awk '/NEEDED/{gsub(/[\[\]]/,"",$5); printf "%s ", $5}')
  glibc=$(objdump -T "$exe" | grep -oE 'GLIBC_[0-9]+\.[0-9]+' | sort -uV | tail -1)
  printf '%-28s %-12s %s\n' "$(basename "$exe")" "$glibc" "$needed"
  minor=${glibc#GLIBC_2.}; [ "$minor" -gt "$worst" ] && worst=$minor
done
echo "glibc floor: 2.$worst"
if readelf -d "$APP/cadent-speech" | grep -q 'NEEDED.*libvulkan'; then
  echo "cadent-speech is linked against the Vulkan loader: the engine names a function src/bin/cadent-speech.rs does not define" >&2
  exit 1
fi
if [ -n "$FLOOR" ] && [ "$worst" -gt "${FLOOR#2.}" ]; then
  echo "the glibc floor is 2.$worst, above $FLOOR" >&2
  exit 1
fi
