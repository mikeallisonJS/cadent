"""Open one of Cadent's windows on macOS and report on it, sending no input.

The macOS twin of `bench/win/ui.ps1`. The window is opened on a scratch data
directory without being activated. It writes down its own pixels, because a
window under a lock screen cannot be read from outside. Its accessibility
tree is read through the AX API, with no screen reader started. Needs the
repo's Python environment for `pyobjc`.

    python ui.py EXE DATA_DIR [--window settings|wizard|history] [--pane NAME] [--look dark|light|contrast]
                 [--do "id,n,text;..."] [--step N] [--png FILE] [--ax FILE] [--stay SECONDS]
                 [--say 'JSON;;JSON']
"""

import argparse
import ctypes
import os
import subprocess
import time

import ApplicationServices as AX
import Quartz

LIBPROC = ctypes.CDLL("/usr/lib/libproc.dylib")


def footprint(pid):
    fields = (ctypes.c_uint64 * 64)()
    if LIBPROC.proc_pid_rusage(pid, 4, ctypes.byref(fields)) != 0:
        return None
    return fields[9] / 2**20, fields[8] / 2**20


def window_of(pid):
    for window in Quartz.CGWindowListCopyWindowInfo(Quartz.kCGWindowListOptionAll, 0):
        bounds = window["kCGWindowBounds"]
        if window["kCGWindowOwnerPID"] == pid and window["kCGWindowLayer"] == 0 and bounds["Height"] > 100:
            return window
    return None


def attribute(element, name):
    error, value = AX.AXUIElementCopyAttributeValue(element, name, None)
    return value if error == 0 else None


def settable(element, name):
    error, yes = AX.AXUIElementIsAttributeSettable(element, name, None)
    return error == 0 and bool(yes)


def describe(element, depth, lines):
    if len(lines) > 900 or depth > 18:
        return
    role = attribute(element, "AXRole") or "?"
    words = [str(role).removeprefix("AX")]
    subrole = attribute(element, "AXSubrole")
    if subrole:
        words.append(f"({str(subrole).removeprefix('AX')})")
    for label, name in (("title", "AXTitle"), ("description", "AXDescription"), ("help", "AXHelp")):
        text = attribute(element, name)
        if text:
            words.append(f'{label}="{text}"')
    value = attribute(element, "AXValue")
    if value is not None and not str(value).startswith("<AXValue"):
        words.append(f'value="{value}"')
    if attribute(element, "AXSelected"):
        words.append("selected")
    if settable(element, "AXFocused"):
        words.append("focusable")
    if attribute(element, "AXEnabled") is False:
        words.append("disabled")
    error, actions = AX.AXUIElementCopyActionNames(element, None)
    if error == 0 and actions:
        words.append("[" + ",".join(str(a).removeprefix("AX") for a in actions) + "]")
    lines.append("  " * depth + " ".join(words))
    for child in attribute(element, "AXChildren") or []:
        describe(child, depth + 1, lines)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("exe")
    parser.add_argument("data")
    parser.add_argument("--window", default="settings")
    parser.add_argument("--pane", default="")
    parser.add_argument("--look", default="dark")
    parser.add_argument("--do", default="")
    parser.add_argument("--step", default="")
    parser.add_argument("--png", default="")
    parser.add_argument("--ax", default="")
    parser.add_argument("--stay", type=float, default=0.0)
    parser.add_argument("--say", default="", help="lines a resident process would send, ';;' between them")
    args = parser.parse_args()

    env = dict(os.environ, CADENT_DATA_DIR=args.data, CADENT_UI_LOOK=args.look, CADENT_UI_NO_MIC="1",
               CADENT_UI_NO_ACTIVATE="1", CADENT_UI_AT="60,60", CADENT_UI_QUIT_AFTER=str(int(args.stay) + 3),
               CADENT_UI_DO=args.do, CADENT_UI_STEP=args.step, CADENT_UI_SNAPSHOT=args.png)
    command = [args.exe, "--window", args.window] + (["--pane", args.pane] if args.pane else [])
    if args.say:
        command.append("--linked")
    front_before = AX.NSWorkspace.sharedWorkspace().frontmostApplication().processIdentifier()
    started = time.perf_counter()
    process = subprocess.Popen(command, env=env, stdin=subprocess.PIPE if args.say else None,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if args.say:
        process.stdin.write(("\n".join(args.say.split(";;")) + "\n").encode())
        process.stdin.flush()
    window = None
    while window is None and time.perf_counter() - started < 10:
        window = window_of(process.pid)
        if window is None:
            time.sleep(0.004)
    to_window = time.perf_counter() - started
    if window is None:
        print("no window in 10 s")
        process.kill()
        return
    time.sleep(1.2)
    bounds = window["kCGWindowBounds"]
    front_after = AX.NSWorkspace.sharedWorkspace().frontmostApplication().processIdentifier()
    memory = footprint(process.pid)
    elements = 0
    if args.ax:
        lines = []
        for _second_look in range(2):
            lines = []
            for each in attribute(AX.AXUIElementCreateApplication(process.pid), "AXWindows") or []:
                describe(each, 0, lines)
            time.sleep(0.6)
        elements = len(lines)
        with open(args.ax, "w", encoding="utf-8") as out:
            out.write("\n".join(lines) + "\n")
    time.sleep(args.stay)
    process.wait(timeout=20)
    gone = footprint(process.pid) is None
    print(f"{args.window} {args.pane or args.step or ''} {args.look}: to_window_ms={to_window * 1000:.0f} "
          f"size={int(bounds['Width'])}x{int(bounds['Height'])} took_the_front={front_after == process.pid} "
          f"front_unchanged={front_after == front_before} footprint={memory[0]:.1f} resident={memory[1]:.1f} MiB "
          f"ax_elements={elements} png={'yes' if args.png and os.path.exists(args.png) else 'no'} gone_after_close={gone}")


if __name__ == "__main__":
    main()
