"""Reads a StatusNotifierItem's menu over D-Bus, or clicks the first enabled item
whose label contains a word. It talks only to the tray item named.

    python tray_menu.py <bus-name> [<word>]
"""

import json
import subprocess
import sys

name = sys.argv[1]


def layout():
    out = subprocess.run(["busctl", "--user", "--json=short", "call", "--", name, "/MenuBar", "com.canonical.dbusmenu",
                          "GetLayout", "iias", "0", "-1", "0"], capture_output=True, text=True).stdout
    items = []

    def walk(node):
        ident, props, children = node
        label = props.get("label", {}).get("data")
        if label:
            items.append((ident, label, props.get("toggle-state", {}).get("data"),
                          props.get("enabled", {}).get("data", True)))
        for child in children:
            walk(child["data"])

    walk(json.loads(out)["data"][1])
    return items


if len(sys.argv) > 2:
    wanted = sys.argv[2]
    for ident, label, _tick, _enabled in layout():
        if _enabled and wanted.lower() in label.lower():
            subprocess.run(["busctl", "--user", "call", "--", name, "/MenuBar", "com.canonical.dbusmenu", "Event",
                            "isvu", str(ident), "clicked", "s", "", "0"], capture_output=True)
            print(f"clicked {label!r}")
            break
    else:
        print(f"no item like {wanted!r}")
else:
    for _ident, label, tick, enabled in layout():
        mark = {1: "[x]", 0: "[ ]"}.get(tick, "   ")
        print(f"   {mark} {label}{'' if enabled else '  (disabled)'}")
