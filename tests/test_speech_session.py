"""When the worker runs, what it lands on and when it goes."""

import pytest

from cadent import speech_session
from cadent.speech_session import (
    PROOF_SECONDS,
    SHADER_BUILDING_SECONDS,
    SpeechSession,
    SpeechWorker,
    WorkerError,
)
from cadent.speech_worker import Load, Loaded, Run, Transcript, WarmUp


class FakeWorker:
    def __init__(self, broken):
        self.broken = broken
        self.alive = True
        self.pid = id(self)
        self.asked = []
        self.stopped = False
        self.backend = ""

    def ask(self, request, timeout):
        self.asked.append(request)
        if isinstance(request, Load):
            self.backend = request.backend
            if ("load", self.backend) in self.broken:
                raise WorkerError("cannot load")
            return Loaded(self.backend, "a device")
        if isinstance(request, WarmUp) and ("warm up", self.backend) in self.broken:
            self.alive = False
            raise WorkerError("died")
        return Transcript("hello")

    def stop(self):
        self.stopped = True
        self.alive = False


@pytest.fixture
def workers():
    return []


@pytest.fixture
def session(workers):
    made = []

    def make(ladder=("vulkan", "cpu"), broken=(), idle_seconds=60.0):
        def start():
            workers.append(FakeWorker(set(broken)))
            return workers[-1]

        made.append(SpeechSession("m.gguf", ladder, 8, idle_seconds, start))
        return made[-1]

    yield make
    for each in made:
        each.close()


def test_a_device_counts_only_after_a_warm_up(session, workers):
    s = session()
    s.load()
    assert s.landed_on == "vulkan"
    assert workers[0].asked == [Load("m.gguf", "vulkan", 8),
                                WarmUp(SHADER_BUILDING_SECONDS)]


def test_only_the_first_gpu_load_builds_shaders(session, workers):
    s = session()
    s.load()
    s.unload()
    s.load()
    assert workers[1].asked[-1] == WarmUp(PROOF_SECONDS)


def test_the_cpu_has_no_shaders_to_build(session, workers):
    s = session(ladder=("cpu",))
    s.load()
    assert workers[0].asked[-1] == WarmUp(PROOF_SECONDS)


@pytest.mark.parametrize("stage", ["load", "warm up"])
def test_a_gpu_that_fails_is_replaced_by_the_cpu(session, workers, stage):
    s = session(broken=[(stage, "vulkan")])
    s.load()
    assert s.landed_on == "cpu"
    assert not workers[0].alive


def test_a_reload_does_not_retry_a_gpu_that_failed(session, workers):
    s = session(broken=[("load", "vulkan")])
    s.load()
    s.unload()
    s.load()
    assert [w.backend for w in workers] == ["vulkan", "cpu", "cpu"]


def test_nothing_that_works_is_an_error_that_leaves_no_worker(session, workers):
    s = session(broken=[("load", "vulkan"), ("load", "cpu")])
    with pytest.raises(WorkerError, match="any device"):
        s.load()
    assert s.worker_pid is None


def test_loading_twice_keeps_the_one_worker(session, workers):
    s = session()
    s.load()
    s.load()
    assert len(workers) == 1


def test_a_run_brings_back_a_worker_that_was_unloaded_or_died(session, workers):
    s = session()
    assert s.run(b"\0" * 4) == "hello"
    s.unload()
    assert s.run(b"\0" * 4) == "hello"
    workers[-1].alive = False
    assert s.run(b"\0" * 4, ("Cadent",)) == "hello"
    assert len(workers) == 3
    assert workers[-1].asked[-1] == Run(b"\0" * 4, ("Cadent",))


def test_a_spell_of_disuse_unloads_the_worker(session, workers):
    s = session(idle_seconds=0.05)
    s.load()
    s._idle_timer.join(5)
    assert workers[0].stopped
    assert s.worker_pid is None


def test_use_restarts_the_idle_clock(session, workers):
    s = session()
    s.load()
    first = s._idle_timer
    s.run(b"\0" * 4)
    assert s._idle_timer is not first
    assert first.finished.is_set()


def test_a_closed_session_refuses_to_start_again(session, workers):
    s = session()
    s.load()
    s.close()
    assert workers[0].stopped
    with pytest.raises(WorkerError, match="closed"):
        s.load()


@pytest.fixture
def real_worker():
    worker = SpeechWorker()
    yield worker
    if worker.alive:
        worker.kill()


def test_a_real_worker_leaves_when_asked(real_worker):
    real_worker.stop()
    assert not real_worker.alive
    assert real_worker._process.exitcode == 0


def test_a_real_worker_leaves_when_the_pipe_closes(real_worker):
    real_worker._conn.close()
    real_worker._process.join(30)
    assert real_worker._process.exitcode == 0


def test_a_worker_that_died_is_an_error_and_not_a_hang(real_worker):
    real_worker.kill()
    with pytest.raises(WorkerError, match="stopped unexpectedly"):
        real_worker.ask(WarmUp((1,)), timeout=30)


def test_a_worker_that_dies_while_it_is_asked_is_an_error(real_worker, monkeypatch):
    monkeypatch.setattr(real_worker._conn, "send",
                        lambda request: real_worker._process.kill(), raising=False)
    with pytest.raises(WorkerError, match="stopped unexpectedly"):
        real_worker.ask(WarmUp((1,)), timeout=30)


def test_a_refusal_carries_the_worker_s_words(real_worker):
    with pytest.raises(WorkerError, match="no model is loaded"):
        real_worker.ask(Run(b""), timeout=30)


def test_a_worker_that_never_answers_is_killed(real_worker, monkeypatch):
    monkeypatch.setattr(real_worker._conn, "send", lambda request: None, raising=False)
    with pytest.raises(WorkerError, match="did not answer"):
        real_worker.ask(WarmUp((1,)), timeout=0.1)
    assert not real_worker.alive


def test_quitting_stops_every_live_worker(real_worker):
    speech_session._stop_live_workers()
    assert not real_worker.alive
