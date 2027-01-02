"""A window that, when a key is pressed in it, asks the compositor for an activation token the way a
launcher does and starts a command with it in XDG_ACTIVATION_TOKEN.

    python token_launch.py <command> [args...]
"""

import os
import subprocess
import sys

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import GLib, Gtk  # noqa: E402


def activate(app):
    window = Gtk.ApplicationWindow(application=app, title="cadent token helper")
    window.set_default_size(320, 120)
    window.present()

    def launch():
        context = window.get_display().get_app_launch_context()
        token = context.get_startup_notify_id(None, [])
        print(f"token given: {bool(token)}, focused: {window.is_active()}", flush=True)
        env = dict(os.environ)
        if token:
            env["XDG_ACTIVATION_TOKEN"] = token
        subprocess.run(sys.argv[1:], env=env)
        GLib.timeout_add(4000, app.quit)
        return False

    keys = Gtk.EventControllerKey()
    keys.connect("key-pressed", lambda *_: launch() or True)
    window.add_controller(keys)


application = Gtk.Application(application_id="com.mikeallisonjs.cadent-rs.tokenhelper")
application.connect("activate", activate)
application.run([])
