"""Cadent's side of the speech worker: when it runs, on what, and when it goes.

A `SpeechSession` stands for one model on one ladder of devices. The worker
behind it comes and goes: `load` starts one, a spell of disuse ends it, and the
next `load` or `run` brings it back. It also comes back if it died in between.

The load rule is the one every Cadent engine follows (`cadent/stt.py`): a device
counts only after a real encode. Here that is a `WarmUp` after each `Load`, and
anything that goes wrong, a worker that dies or hangs included, drops a rung.

The first load on a GPU warms up at every length in `SHADER_BUILDING_SECONDS`.
A GPU driver compiles each shader once per program and keeps it, and a dictation
that meets one uncompiled waits for it: 0.7 to 4 s on an RTX 4090. Later loads
find them in the driver's cache and only prove the device.
"""

from __future__ import annotations

import atexit
import logging
import multiprocessing
import threading
import weakref
from collections.abc import Callable
from multiprocessing.connection import Connection, wait

from .speech_worker import (
    BYTES_PER_SAMPLE,
    SAMPLE_RATE,
    Failed,
    Load,
    Loaded,
    Reply,
    Request,
    Run,
    Unload,
    WarmUp,
    serve,
)

log = logging.getLogger(__name__)

IDLE_SECONDS = 300.0
PROOF_SECONDS = (1,)
SHADER_BUILDING_SECONDS = (1, 4, 12, 60)
LOAD_TIMEOUT_S = 120.0
RUN_TIMEOUT_FLOOR_S = 60.0
EXIT_GRACE_S = 5.0


class WorkerError(RuntimeError):
    """The worker refused, died or stopped answering."""


class SpeechWorker:
    """One worker process and the pipe to it."""

    def __init__(self) -> None:
        context = multiprocessing.get_context("spawn")
        self._conn, theirs = context.Pipe()
        self._process = context.Process(target=serve, args=(theirs,),
                                        name="cadent-speech", daemon=True)
        self._process.start()
        theirs.close()
        _live_workers.add(self)

    @property
    def pid(self) -> int | None:
        return self._process.pid

    @property
    def alive(self) -> bool:
        return self._process.is_alive()

    def ask(self, request: Request, timeout: float) -> Reply:
        """The worker's answer, or `WorkerError`. One that does not answer in
        time is killed: a hang in a GPU driver has no gentler end.

        The process is watched beside the pipe, because the pipe alone misses a
        worker that dies while starting. Until the child has taken its end,
        Windows holds a duplicate of it in this process, which keeps the pipe open.
        """
        try:
            self._conn.send(request)
            if not wait([self._conn, self._process.sentinel], timeout):
                self.kill()
                raise WorkerError(f"the speech worker did not answer in {timeout:.0f} s")
            if not self._conn.poll():
                raise EOFError
            reply = self._conn.recv()
        except (EOFError, OSError) as exc:
            self._process.join(EXIT_GRACE_S)
            raise WorkerError("the speech worker stopped unexpectedly "
                              f"(exit code {self._process.exitcode})") from exc
        if isinstance(reply, Failed):
            raise WorkerError(reply.error)
        return reply

    def stop(self) -> None:
        """Let it close its model and leave; kill it if it won't."""
        _send_goodbye(self._conn)
        self._process.join(EXIT_GRACE_S)
        if self._process.is_alive():
            log.warning("speech worker %s ignored the unload; killing it", self.pid)
            self.kill()

    def kill(self) -> None:
        self._process.kill()
        self._process.join(EXIT_GRACE_S)


def _send_goodbye(conn: Connection) -> None:
    try:
        conn.send(Unload())
    except (OSError, ValueError):
        pass


_live_workers: weakref.WeakSet[SpeechWorker] = weakref.WeakSet()


@atexit.register
def _stop_live_workers() -> None:
    for worker in list(_live_workers):
        if worker.alive:
            worker.stop()


class SpeechSession:
    def __init__(self, model_path: str, ladder: tuple[str, ...], threads: int,
                 idle_seconds: float = IDLE_SECONDS,
                 start_worker: Callable[[], SpeechWorker] = SpeechWorker) -> None:
        self._model_path = model_path
        self._ladder = ladder
        self._threads = threads
        self._idle_seconds = idle_seconds
        self._start_worker = start_worker
        self._lock = threading.Lock()
        self._worker: SpeechWorker | None = None
        self._idle_timer: threading.Timer | None = None
        self._closed = False
        self._shaders_built = False
        self.landed_on = ""

    @property
    def worker_pid(self) -> int | None:
        worker = self._worker
        return worker.pid if worker is not None and worker.alive else None

    def load(self) -> None:
        """Have a proven worker resident. Blocks; cheap when there is one."""
        with self._lock:
            self._ensure_loaded()
            self._restart_idle_clock()

    def run(self, pcm: bytes, vocabulary: tuple[str, ...] = ()) -> str:
        audio_seconds = len(pcm) / BYTES_PER_SAMPLE / SAMPLE_RATE
        with self._lock:
            worker = self._ensure_loaded()
            try:
                reply = worker.ask(Run(pcm, vocabulary),
                                   RUN_TIMEOUT_FLOOR_S + audio_seconds)
            finally:
                self._restart_idle_clock()
        return reply.text

    def unload(self) -> None:
        with self._lock:
            self._stop_worker()

    def close(self) -> None:
        """Unload for good: a load still queued behind this one is refused."""
        self._closed = True
        self.unload()

    def close_in_background(self) -> None:
        self._closed = True
        threading.Thread(target=self.unload, daemon=True).start()

    def _ensure_loaded(self) -> SpeechWorker:
        if self._closed:
            raise WorkerError("this speech session is closed")
        if self._worker is not None and self._worker.alive:
            return self._worker
        self._worker = None
        last: Exception | None = None
        for rung, backend in enumerate(self._ladder):
            try:
                self._prove(backend)
            except WorkerError as exc:
                last = exc
                log.warning("speech model unusable on %s; trying the next device",
                            backend, exc_info=True)
                self._stop_worker()
                continue
            self._ladder = self._ladder[rung:]
            return self._worker
        raise WorkerError(f"the speech model could not start on any device: {last}")

    def _prove(self, backend: str) -> None:
        self._worker = self._start_worker()
        landed = self._worker.ask(
            Load(self._model_path, backend, self._threads), LOAD_TIMEOUT_S)
        assert isinstance(landed, Loaded)
        first_on_gpu = landed.backend != "cpu" and not self._shaders_built
        self._worker.ask(
            WarmUp(SHADER_BUILDING_SECONDS if first_on_gpu else PROOF_SECONDS),
            LOAD_TIMEOUT_S)
        self._shaders_built = self._shaders_built or first_on_gpu
        self.landed_on = landed.backend
        log.info("speech model loaded on %s (%s), worker %s",
                 landed.backend, landed.device, self._worker.pid)

    def _stop_worker(self) -> None:
        if self._idle_timer is not None:
            self._idle_timer.cancel()
            self._idle_timer = None
        worker, self._worker = self._worker, None
        if worker is not None and worker.alive:
            worker.stop()

    def _restart_idle_clock(self) -> None:
        if self._idle_timer is not None:
            self._idle_timer.cancel()
        self._idle_timer = threading.Timer(self._idle_seconds, self._unload_if_idle)
        self._idle_timer.daemon = True
        self._idle_timer.start()

    def _unload_if_idle(self) -> None:
        with self._lock:
            if threading.current_thread() is not self._idle_timer:
                return
            log.info("speech model idle for %.0f s; unloading it", self._idle_seconds)
            self._stop_worker()
