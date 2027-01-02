"""The accessibility tree of one process, read over the AT-SPI bus. No screen reader is started.

    python atspi.py PID [OUT.txt]

Needs the system Python for `gi` and the Atspi typelib that `at-spi2-core` ships.
"""

import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi  # noqa: E402

STATES = ("FOCUSABLE", "FOCUSED", "CHECKED", "SELECTED", "EXPANDABLE", "EXPANDED", "EDITABLE", "ENABLED",
          "SHOWING", "SELECTABLE", "MULTI_LINE", "SINGLE_LINE", "READ_ONLY")


def application(pid):
    desktop = Atspi.get_desktop(0)
    for index in range(desktop.get_child_count()):
        app = desktop.get_child_at_index(index)
        try:
            if app is not None and app.get_process_id() == pid:
                return app
        except Exception:
            continue
    return None


def describe(node, depth, lines, counts):
    if node is None or depth > 24 or len(lines) > 1500:
        return
    role = node.get_role_name()
    counts[role] = counts.get(role, 0) + 1
    words = [role]
    name = node.get_name()
    if name:
        words.append(f"name={name!r}")
    elif role not in ("filler", "panel", "application", "frame", "scroll pane", "section", "unknown"):
        counts["(unnamed) " + role] = counts.get("(unnamed) " + role, 0) + 1
    text = node.get_description()
    if text:
        words.append(f"description={text!r}")
    held = node.get_state_set()
    states = [state.lower() for state in STATES if held.contains(getattr(Atspi.StateType, state))]
    if states:
        words.append("[" + " ".join(states) + "]")
    try:
        value = node.get_value_iface()
        if value is not None:
            words.append(f"value={value.get_current_value():g} in {value.get_minimum_value():g}..{value.get_maximum_value():g}")
    except Exception:
        pass
    try:
        action = node.get_action_iface()
        if action is not None and action.get_n_actions():
            words.append("actions=" + ",".join(action.get_action_name(i) for i in range(action.get_n_actions())))
    except Exception:
        pass
    try:
        shown = node.get_text_iface()
        if shown is not None and role in ("entry", "text", "password text", "paragraph"):
            words.append(f"text={Atspi.Text.get_text(shown, 0, min(shown.get_character_count(), 80))!r}")
    except Exception:
        pass
    lines.append("  " * depth + " ".join(words))
    for index in range(node.get_child_count()):
        describe(node.get_child_at_index(index), depth + 1, lines, counts)


def main():
    pid = int(sys.argv[1])
    Atspi.init()
    app = None
    for _ in range(40):
        app = application(pid)
        if app is not None and app.get_child_count():
            break
        time.sleep(0.25)
    if app is None:
        print(f"atspi: no application for pid {pid} on the accessibility bus")
        return 1
    lines, counts = [], {}
    describe(app, 0, lines, counts)
    tally = ", ".join(f"{count} {role}" for role, count in sorted(counts.items()))
    lines.append("")
    lines.append(f"# {len(lines) - 1} elements: {tally}")
    text = "\n".join(lines) + "\n"
    if len(sys.argv) > 2:
        with open(sys.argv[2], "w") as out:
            out.write(text)
        print(lines[-1][2:])
    else:
        print(text, end="")
    return 0


sys.exit(main())
