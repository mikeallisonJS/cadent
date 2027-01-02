"""Send a Mac user's shortcuts into Cadent's settings window and say what happened.

Opens the settings window on scratch data, by hand, on its App overrides
page, which has a text box. Every key goes through `cadent press-keys`,
which sends nothing unless that window's process is in front. The text box
is given the keyboard through the accessibility API, not with the pointer.
The clipboard is saved first, every kind of data on it, and put back after.

    python live_keys.py <release dir> <scratch data dir>

Stops before sending anything when the screen is locked or the pointer moved
in the last two minutes.
"""

import os
import subprocess
import sys
import time

import ApplicationServices as AX

IDLE_SECONDS = 120


def run(*command):
    return subprocess.run(command, capture_output=True, text=True).stdout.strip()


def attribute(element, name):
    error, value = AX.AXUIElementCopyAttributeValue(element, name, None)
    return value if error == 0 else None


def find(element, role, depth=0):
    if attribute(element, "AXRole") == role:
        return element
    if depth > 12:
        return None
    for child in attribute(element, "AXChildren") or []:
        found = find(child, role, depth + 1)
        if found is not None:
            return found
    return None


def menu_titles(app):
    bar = attribute(app, "AXMenuBar")
    titles = {}
    for item in (attribute(bar, "AXChildren") or [])[1:]:
        menu = (attribute(item, "AXChildren") or [None])[0]
        titles[str(attribute(item, "AXTitle"))] = [
            str(attribute(entry, "AXTitle") or "-") + (
                f" ({attribute(entry, 'AXMenuItemCmdChar')})" if attribute(entry, "AXMenuItemCmdChar") else "")
            for entry in (attribute(menu, "AXChildren") or [])
        ] if menu is not None else []
    return titles


def main():
    release, data = sys.argv[1], sys.argv[2]
    cadent, settings = os.path.join(release, "cadent"), os.path.join(release, "cadent-settings")
    state = run(cadent, "permissions")
    if "screen_locked=true" in state or "accessibility=missing" in state:
        print("the screen is locked or Accessibility is missing; nothing was done")
        return 1
    if float(run(cadent, "pointer-idle-seconds")) < IDLE_SECONDS:
        print(f"someone moved the pointer in the last {IDLE_SECONDS} s; nothing was done")
        return 1
    saved = os.path.join(data, "clipboard.saved")
    print(run(cadent, "clipboard", "save", saved))

    env = dict(os.environ, CADENT_DATA_DIR=data, CADENT_UI_NO_MIC="1", CADENT_UI_QUIT_AFTER="40")
    window = subprocess.Popen([settings, "--window", "settings", "--pane", "overrides"], env=env,
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    pid = str(window.pid)
    time.sleep(2.0)
    app = AX.AXUIElementCreateApplication(window.pid)
    attribute(app, "AXWindows")
    time.sleep(0.6)

    def keys(chord, hold="60"):
        out = subprocess.run([cadent, "press-keys", chord, hold, pid], capture_output=True, text=True)
        time.sleep(0.5)
        return out.returncode == 0

    try:
        print("in front:", attribute(app, "AXFrontmost"))
        for title, entries in menu_titles(app).items():
            print(f"menu {title}: {', '.join(entries)}")
        box = None
        for _look in range(10):
            windows = attribute(app, "AXWindows") or []
            box = find(windows[0], "AXTextField") if windows else None
            if box is not None:
                break
            time.sleep(0.3)
        if box is None:
            print("no text box found; no key was sent")
            return 1
        AX.AXUIElementSetAttributeValue(box, "AXFocused", True)
        time.sleep(0.4)

        def value():
            return str(attribute(box, "AXValue") or "")

        typed = keys("c") and keys("a") and keys("b")
        print(f"typed c, a, b: sent={typed} the box holds {value()!r}")
        keys("<cmd>+a")
        keys("<cmd>+c")
        copied = run("pbpaste")
        print(f"Cmd+A then Cmd+C: the clipboard holds {copied!r}")
        keys("<cmd>+v")
        print(f"Cmd+V over the selection: the box holds {value()!r}")
        keys("<cmd>+v")
        print(f"Cmd+V again: the box holds {value()!r}")
        keys("<cmd>+z")
        print(f"Cmd+Z: the box holds {value()!r}")
        keys("<cmd>+a")
        keys("<cmd>+x")
        print(f"Cmd+A then Cmd+X: the box holds {value()!r}, the clipboard {run('pbpaste')!r}")
        keys("<cmd>+w")
        time.sleep(1.0)
        print("Cmd+W:", "the window closed" if window.poll() is not None else "the window is still open")
    finally:
        if window.poll() is None:
            window.terminate()
        print(run(cadent, "clipboard", "restore", saved))
        open(saved, "w").close()
        print("clipboard as left:", run(cadent, "clipboard", "types").split(" change_count")[0])
    return 0


if __name__ == "__main__":
    sys.exit(main())
