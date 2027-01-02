"""A stand-in for the desktop's notification service, for a session that has none.

    python notice_server.py LOG [--click WORD]

Owns `org.freedesktop.Notifications` on the session bus it is started on, writes each
notification to LOG, and, with `--click WORD`, answers one whose title holds WORD as a person
clicking it would: the `default` action is invoked a second later, then it is closed.
"""

import sys

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

NAME = "org.freedesktop.Notifications"
PATH = "/org/freedesktop/Notifications"


class Notifications(dbus.service.Object):
    def __init__(self, bus, log, click):
        super().__init__(dbus.service.BusName(NAME, bus), PATH)
        self.log, self.click, self.count = log, click, 0

    def note(self, line):
        with open(self.log, "a") as out:
            out.write(line + "\n")

    @dbus.service.method(NAME, out_signature="as")
    def GetCapabilities(self):
        return ["actions", "body"]

    @dbus.service.method(NAME, out_signature="ssss")
    def GetServerInformation(self):
        return ("cadent-bench", "cadent", "0", "1.2")

    @dbus.service.method(NAME, in_signature="susssasa{sv}i", out_signature="u")
    def Notify(self, app, replaces, icon, title, body, actions, hints, timeout):
        self.count += 1
        number = self.count
        self.note(f"notify {number}: {title} | {body} | actions {[str(a) for a in actions]} | entry {hints.get('desktop-entry')}")
        if self.click and self.click in title and "default" in actions:
            GLib.timeout_add(1000, self.clicked, number)
        return dbus.UInt32(number)

    def clicked(self, number):
        self.note(f"click {number}")
        self.ActionInvoked(number, "default")
        self.NotificationClosed(number, 2)
        return False

    @dbus.service.method(NAME, in_signature="u")
    def CloseNotification(self, number):
        self.NotificationClosed(number, 3)

    @dbus.service.signal(NAME, signature="us")
    def ActionInvoked(self, number, action):
        pass

    @dbus.service.signal(NAME, signature="uu")
    def NotificationClosed(self, number, reason):
        pass


dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
click = sys.argv[sys.argv.index("--click") + 1] if "--click" in sys.argv else None
Notifications(dbus.SessionBus(), sys.argv[1], click)
GLib.MainLoop().run()
