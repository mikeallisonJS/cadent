#!/bin/sh
# prints the real session's clipboard and primary selection as type lists and hashes; never writes them
printf "clipboard: types=[%s] sha=%s | primary: types=[%s] sha=%s\n" "$(wl-paste -l 2>/dev/null | tr '\n' ' ')" "$(wl-paste -n 2>/dev/null | sha256sum | cut -c1-16)" "$(wl-paste -p -l 2>/dev/null | tr '\n' ' ')" "$(wl-paste -p -n 2>/dev/null | sha256sum | cut -c1-16)"
