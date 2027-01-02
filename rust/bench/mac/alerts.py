"""Hear what Cadent's windows announce on macOS, with no screen reader started.

The macOS twin of `bench/win/alerts.ps1`. It opens the wizard and then the
settings window on a scratch data directory, without activating either,
listens on that process for the accessibility notification a screen reader
speaks (`AXAnnouncementRequested`), presses controls through their
accessibility action, and prints what was announced. No key is sent, the
pointer is not moved and the clipboard is not touched. VoiceOver is not
started, so nothing is spoken.

    python alerts.py EXE DATA_DIR
"""

import os
import subprocess
import sys
import time

import ApplicationServices as AX
import CoreFoundation as CF
import objc

HEARD = []


@objc.callbackFor(AX.AXObserverCreateWithInfoCallback)
def on_notification(_observer, _element, _notification, info, _context):
    HEARD.append(str((info or {}).get("AXAnnouncementKey", "(no words)")))


def attribute(element, name):
    error, value = AX.AXUIElementCopyAttributeValue(element, name, None)
    return value if error == 0 else None


def find(element, role, title, depth=0):
    if depth > 18:
        return None
    named = attribute(element, "AXTitle") or attribute(element, "AXDescription")
    if attribute(element, "AXRole") == role and named == title:
        return element
    for child in attribute(element, "AXChildren") or []:
        found = find(child, role, title, depth + 1)
        if found is not None:
            return found
    return None


def said(seconds):
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        CF.CFRunLoopRunInMode(CF.kCFRunLoopDefaultMode, 0.1, False)
    words, HEARD[:] = list(HEARD), []
    return " ; ".join(words) or "(nothing)"


def open_window(exe, data, window, pane):
    env = dict(os.environ, CADENT_DATA_DIR=data, CADENT_UI_NO_MIC="1", CADENT_UI_NO_ACTIVATE="1",
               CADENT_UI_AT="60,60", CADENT_UI_QUIT_AFTER="25")
    command = [exe, "--window", window] + (["--pane", pane] if pane else [])
    process = subprocess.Popen(command, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    app = AX.AXUIElementCreateApplication(process.pid)
    root = None
    until = time.monotonic() + 10
    while root is None and time.monotonic() < until:
        time.sleep(0.2)
        windows = attribute(app, "AXWindows") or []
        root = windows[0] if windows else None
    if root is None:
        process.kill()
        sys.exit(f"the accessibility API shows no window for {window}; with the screen locked it shows none")
    error, observer = AX.AXObserverCreateWithInfoCallback(process.pid, on_notification, None)
    if error != 0:
        process.kill()
        sys.exit(f"no observer: AX error {error}")
    AX.AXObserverAddNotification(observer, app, "AXAnnouncementRequested", None)
    CF.CFRunLoopAddSource(CF.CFRunLoopGetCurrent(), AX.AXObserverGetRunLoopSource(observer), CF.kCFRunLoopDefaultMode)
    return process, root, observer


def press(root, role, title):
    control = None
    until = time.monotonic() + 3
    while control is None and time.monotonic() < until:
        control = find(root, role, title)
        if control is None:
            CF.CFRunLoopRunInMode(CF.kCFRunLoopDefaultMode, 0.3, False)
    if control is None:
        return f'no {role} named "{title}"'
    error = AX.AXUIElementPerformAction(control, "AXPress")
    return "pressed" if error == 0 else f"AX error {error}"


def choose_first(root, title):
    rows = None
    until = time.monotonic() + 3
    while not rows and time.monotonic() < until:
        table = find(root, "AXList", title)
        rows = attribute(table, "AXChildren") if table is not None else None
        if not rows:
            CF.CFRunLoopRunInMode(CF.kCFRunLoopDefaultMode, 0.3, False)
    if not rows:
        return "no row"
    named = attribute(rows[0], "AXTitle") or attribute(rows[0], "AXValue") or attribute(rows[0], "AXDescription")
    error = AX.AXUIElementPerformAction(rows[0], "AXPress")
    return f'"{named}"' if error == 0 else f"AX error {error}"


def main():
    exe, data = sys.argv[1], sys.argv[2]
    front = AX.NSWorkspace.sharedWorkspace().frontmostApplication().processIdentifier()
    print("== the wizard: Next and Back through their accessibility action")
    process, root, _observer = open_window(exe, data, "wizard", "")
    print("before anything is used:", said(0.8))
    print("Next:", press(root, "AXButton", "Next"), "->", said(1.5))
    print("Back:", press(root, "AXButton", "Back"), "->", said(1.5))
    process.terminate()
    process.wait()
    print("== the settings window, Vocabulary: the first term chosen, removed, and the removal undone")
    process, root, _observer = open_window(exe, data, "settings", "vocabulary")
    print("before anything is used:", said(0.8))
    print("the first term chosen:", choose_first(root, "Vocabulary terms"), "->", said(1.0))
    print("Remove:", press(root, "AXButton", "Remove"), "->", said(1.5))
    print("Undo:", press(root, "AXButton", "Undo"), "->", said(1.5))
    process.terminate()
    process.wait()
    after = AX.NSWorkspace.sharedWorkspace().frontmostApplication().processIdentifier()
    print("the app in front is unchanged:", front == after)


if __name__ == "__main__":
    main()
