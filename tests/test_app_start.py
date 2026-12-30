"""A press of the dictation key (`CadentApp._on_start`).

Built without `__init__`: the press reads config, the tray ledger, a mic
monitor, a recorder and a bridge, and nothing else.
"""

import types

import pytest

from cadent import app as app_mod
from cadent.config import Config


class Sig:
    def __init__(self, log: list[str], name: str) -> None:
        self.log, self.name = log, name

    def emit(self, *_args) -> None:
        self.log.append(self.name)


@pytest.fixture
def app():
    instance = app_mod.CadentApp.__new__(app_mod.CadentApp)
    instance.calls = []
    instance.config = Config()
    instance.tray = types.SimpleNamespace(
        ledger=types.SimpleNamespace(setup_unfinished=False))
    instance.mic_monitor = types.SimpleNamespace(
        suspend=lambda: instance.calls.append("suspend"),
        resume=lambda: instance.calls.append("resume"))
    instance.recorder = types.SimpleNamespace(
        start=lambda: instance.calls.append("record"))
    instance.bridge = types.SimpleNamespace(
        paused_press=Sig(instance.calls, "paused_press"),
        started=Sig(instance.calls, "started"),
        reported=Sig(instance.calls, "reported"))
    instance._recording = False
    instance._served = None
    return instance


def test_a_press_while_paused_only_signals_the_pause(app):
    app.config.paused = True
    app._on_start()
    assert app.calls == ["paused_press"]
    assert not app._recording


def test_the_mic_monitor_is_suspended_before_the_recorder_starts(app):
    app._on_start()
    app._max_timer.cancel()
    assert app.calls == ["suspend", "record", "started"]
    assert app._recording


def test_a_press_tells_the_speech_engine_before_the_recorder_starts(app):
    engine = types.SimpleNamespace(prepare=lambda: app.calls.append("prepare"))
    app._served = app_mod.ServedStt(engine, request=None)
    app._on_start()
    app._max_timer.cancel()
    assert app.calls == ["prepare", "suspend", "record", "started"]


def test_a_press_while_paused_leaves_the_speech_engine_alone(app):
    engine = types.SimpleNamespace(prepare=lambda: app.calls.append("prepare"))
    app._served = app_mod.ServedStt(engine, request=None)
    app.config.paused = True
    app._on_start()
    assert app.calls == ["paused_press"]
