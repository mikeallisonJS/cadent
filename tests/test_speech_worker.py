"""The worker's side of the pipe, with a stand-in for `transcribe_cpp`."""

import os
import sys
import types

import pytest

from cadent.speech_worker import (
    COOPMAT2_SWITCH,
    Failed,
    Load,
    Loaded,
    Run,
    Transcript,
    Unload,
    WarmUp,
    serve,
)


class FakeRuntime:
    def __init__(self):
        self.events = []
        self.broken_runs = False

    def module(self):
        runtime = self

        class Session:
            def run(self, pcm, *, language, vocabulary):
                if runtime.broken_runs:
                    raise MemoryError("no room")
                runtime.events.append(("run", len(pcm), vocabulary))
                return types.SimpleNamespace(text=" hello ")

            def close(self):
                runtime.events.append("session closed")

        class Model:
            device = types.SimpleNamespace(kind="vulkan", description="A card")

            def __init__(self, path, *, backend):
                if backend == "broken":
                    raise RuntimeError("no such backend")
                runtime.events.append(("model", path, backend))

            def session(self, *, n_threads):
                runtime.events.append(("threads", n_threads))
                return Session()

            def close(self):
                runtime.events.append("model closed")

        module = types.ModuleType("transcribe_cpp")
        module.Model = Model
        module.set_log_callback = lambda handler: None
        return module


class ScriptedPipe:
    """Hands `serve` its requests, then ends the way a dead parent does."""

    def __init__(self, *requests):
        self.requests = list(requests)
        self.replies = []

    def recv(self):
        if not self.requests:
            raise EOFError
        return self.requests.pop(0)

    def send(self, reply):
        self.replies.append(reply)


@pytest.fixture
def runtime(monkeypatch, fake_platform):
    from cadent import platform as platform_pkg

    platform_pkg.pin(fake_platform)
    monkeypatch.setenv(COOPMAT2_SWITCH, "0")
    fake = FakeRuntime()
    monkeypatch.setitem(sys.modules, "transcribe_cpp", fake.module())
    monkeypatch.setattr("cadent.speech_worker.signal.signal", lambda *a: None)
    return fake


LOAD = Load("model.gguf", "vulkan", 8)


def test_the_landed_device_is_the_one_the_runtime_reports(runtime):
    pipe = ScriptedPipe(Load("model.gguf", "auto", 4), Unload())
    serve(pipe)
    assert pipe.replies == [Loaded("vulkan", "A card")]
    assert runtime.events[:2] == [("model", "model.gguf", "auto"), ("threads", 4)]


def test_a_run_answers_with_stripped_text_and_passes_the_vocabulary(runtime):
    pipe = ScriptedPipe(LOAD, Run(b"\0" * 8, ("Cadent",)), Run(b"\0" * 8), Unload())
    serve(pipe)
    assert pipe.replies[1:] == [Transcript("hello"), Transcript("hello")]
    assert ("run", 8, ["Cadent"]) in runtime.events
    assert ("run", 8, None) in runtime.events


def test_warming_up_is_a_real_run_at_every_length_asked_for(runtime):
    pipe = ScriptedPipe(LOAD, WarmUp((1, 4)), Unload())
    serve(pipe)
    assert pipe.replies[1] == Transcript("")
    assert [e[1] for e in runtime.events if e[0] == "run"] == [64_000, 256_000]


def test_coopmat2_is_off_before_the_engine_is_imported(runtime, monkeypatch):
    monkeypatch.delenv(COOPMAT2_SWITCH, raising=False)
    serve(ScriptedPipe(LOAD))
    assert os.environ[COOPMAT2_SWITCH] == "1"


@pytest.mark.parametrize("ending", [(Unload(),), ()], ids=["unload", "parent gone"])
def test_the_model_is_closed_on_the_way_out(runtime, ending):
    serve(ScriptedPipe(LOAD, *ending))
    assert runtime.events[-2:] == ["session closed", "model closed"]


def test_a_failure_is_an_answer_and_not_the_end(runtime):
    pipe = ScriptedPipe(Load("model.gguf", "broken", 8), Run(b""), LOAD, Unload())
    serve(pipe)
    assert pipe.replies[0] == Failed("RuntimeError: no such backend")
    assert pipe.replies[1] == Failed("RuntimeError: no model is loaded")
    assert isinstance(pipe.replies[2], Loaded)


def test_a_run_that_fails_leaves_the_model_loaded(runtime):
    runtime.broken_runs = True
    pipe = ScriptedPipe(LOAD, WarmUp((1,)))
    serve(pipe)
    assert pipe.replies[1] == Failed("MemoryError: no room")


def test_the_worker_opts_out_of_throttling_before_anything_else(runtime, fake_platform,
                                                                monkeypatch):
    monkeypatch.setattr(type(fake_platform.desktop), "keep_full_speed",
                        lambda self: runtime.events.append("full speed"))
    serve(ScriptedPipe(LOAD))
    assert runtime.events[0] == "full speed"
