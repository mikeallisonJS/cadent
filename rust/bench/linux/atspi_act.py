"""Work a window of the nested session through AT-SPI's own actions: no key and no pointer is sent.

    python atspi_act.py list
    python atspi_act.py tree APP_NAME
    python atspi_act.py set APP_NAME ROLE TEXT [IN]   put TEXT into the first editable element of ROLE, inside the one named IN
    python atspi_act.py press APP_NAME ROLE NAME      the first action of the element of ROLE named NAME
    python atspi_act.py fill APP_NAME ROLE NAME TEXT  put TEXT into the element of ROLE named NAME
    python atspi_act.py focus APP_NAME ROLE NAME      give that element the keyboard focus
    python atspi_act.py value APP_NAME ROLE NAME N    read the element's value, and set it to N when N is given

It only ever touches the accessibility bus of the session it is run in.
"""

import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi  # noqa: E402


def apps():
    desktop = Atspi.get_desktop(0)
    found = []
    for index in range(desktop.get_child_count()):
        app = desktop.get_child_at_index(index)
        if app is not None:
            found.append(app)
    return found


def walk(node, depth=0):
    if node is None or depth > 30:
        return
    yield node, depth
    for index in range(node.get_child_count()):
        yield from walk(node.get_child_at_index(index), depth + 1)


def find(app_name, role, name=None, editable=False, inside=None):
    for app in apps():
        if app.get_name() != app_name:
            continue
        for node, _ in walk(app):
            if node.get_role_name() != role:
                continue
            if name is not None and node.get_name() != name:
                continue
            if editable and node.get_editable_text_iface() is None:
                continue
            if inside is not None and node.get_parent().get_name() != inside:
                continue
            return node
    return None


def main():
    Atspi.init()
    verb = sys.argv[1]
    if verb == "list":
        for app in apps():
            print(app.get_name(), app.get_process_id(), app.get_child_count())
        return 0
    if verb == "tree":
        for app in apps():
            if app.get_name() == sys.argv[2]:
                for node, depth in walk(app):
                    print("  " * depth + f"{node.get_role_name()} {node.get_name()!r}")
        return 0
    for _ in range(40):
        if verb == "set":
            node = find(sys.argv[2], sys.argv[3], editable=True, inside=sys.argv[5] if len(sys.argv) > 5 else None)
        else:
            node = find(sys.argv[2], sys.argv[3], sys.argv[4])
        if node is not None:
            break
        time.sleep(0.25)
    else:
        print(f"atspi_act: no {sys.argv[3]} in {sys.argv[2]}")
        return 1
    if verb == "set":
        print("set:", node.get_editable_text_iface().set_text_contents(sys.argv[4]))
    elif verb == "fill":
        print("fill:", node.get_editable_text_iface().set_text_contents(sys.argv[5]))
    elif verb == "value":
        value = node.get_value_iface()
        if len(sys.argv) > 5:
            print("value set:", value.set_current_value(float(sys.argv[5])))
        print(f"value: {value.get_current_value():g} ({value.get_minimum_value():g} to {value.get_maximum_value():g})")
    elif verb == "focus":
        print("focus:", node.get_component_iface().grab_focus())
    else:
        print("press:", node.get_action_iface().do_action(0))
    return 0


sys.exit(main())
