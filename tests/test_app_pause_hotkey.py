"""The pause hotkey (#65): a chord that does what the tray's Pause item does.

Built without `__init__`, like test_app_permission: the handler reads the
config, routes through `_toggle_pause`, and says what happened in a toast,
because a hotkey press has no feedback next to it (m4 spec §3.3).
"""

import types

import pytest
from conftest import make_platform

from cadent import app as app_mod
from cadent.config import Config


@pytest.fixture
def app(pinned_win32_facts):
    instance = app_mod.CadentApp.__new__(app_mod.CadentApp)
    instance.config = Config()
    instance.platform = make_platform()
    instance.toggles = []
    instance.toasts = []

    def toggle(paused: bool) -> None:
        instance.toggles.append(paused)
        instance.config.paused = paused

    instance._toggle_pause = toggle
    instance.tray = types.SimpleNamespace(
        message=lambda title, body, *_: instance.toasts.append(body))
    return instance


def test_the_hotkey_pauses_then_resumes_through_the_trays_path(app):
    app._on_pause_hotkey()
    app._on_pause_hotkey()
    assert app.toggles == [True, False]
    assert "paused" in app.toasts[0] and "resumed" in app.toasts[1]


def test_an_unset_pause_hotkey_binds_no_chord(app):
    assert app._pause_combo() is None


def test_a_set_pause_hotkey_is_the_chord_the_listener_binds(app):
    app.config.pause_hotkey = "<ctrl>+<alt>+p"
    assert app._pause_combo() == "<ctrl>+<alt>+p"
