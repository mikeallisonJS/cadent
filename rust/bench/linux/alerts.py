"""What a process announces over AT-SPI, heard as a screen reader would hear it, with none started.

    python alerts.py PID SECONDS

Listens on the accessibility bus for `object:announcement`, which is what a live region's change
is sent as, and prints each one from the process named with how politely it asks to be said.
"""

import sys

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

pid, seconds = int(sys.argv[1]), float(sys.argv[2])
POLITENESS = {0: "none", 1: "polite", 2: "assertive"}


def heard(event):
    try:
        if event.source.get_process_id() != pid:
            return
    except Exception:
        return
    words = event.any_data
    if hasattr(words, "get_string"):
        words = words.get_string()
    print(f"announced ({POLITENESS.get(event.detail1, event.detail1)}): {words!r}", flush=True)


Atspi.init()
listener = Atspi.EventListener.new(heard)
listener.register("object:announcement")
GLib.timeout_add(int(seconds * 1000), Atspi.event_quit)
Atspi.event_main()
