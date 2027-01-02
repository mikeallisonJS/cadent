#!/bin/sh
# usage: without.sh <path-prefix> <command...>   remove every file whose path starts with the prefix, say what is left
#   of them, and run the command. Only ever inside a mount namespace where that directory is an overlay of its own.
P=$1; shift; rm -f "$P"*; echo "files named $P* here: $(ls "$P"* 2>/dev/null | wc -l)"; exec "$@"
