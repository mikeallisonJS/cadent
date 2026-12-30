"""The speech worker: transcribe.cpp in a process of its own.

It cannot live in Cadent's. `transcribe-cpp` and `llama-cpp-python` each ship a
`ggml.dll`, and Windows resolves the second one's import to whichever loaded
first, so the engine and cleanup break each other in one process
(docs/research/transcribe-cpp-engine.md §6).

This module is the child side and the vocabulary both sides speak: `Load`,
`WarmUp`, `Run`, `Unload`, one reply each except the last. The process lives as
long as its model. `Unload` closes the model and ends the process: a process that
only closes its model keeps the GPU driver's context (over 100 MiB committed, on
an RTX 4090), and starting a new one costs 0.3 s. The pipe closing means the same
as `Unload`, and is how the worker learns that Cadent died without saying goodbye.

`transcribe_cpp` is imported here and nowhere else, and only on the first
`Load`. Audio crosses as raw float32 bytes, which keeps numpy out as well.

ggml's use of NVIDIA's `VK_NV_cooperative_matrix2` is switched off before that
import. Measured on an RTX 4090 with the 0.6.0 wheel: it transcribes no faster,
takes two to four times as long to build shaders the first time, and has the
driver commit 3.5 GiB after a hundred dictations, against 1.5 GiB without it.
"""

from __future__ import annotations

import os
import signal
from dataclasses import dataclass
from multiprocessing.connection import Connection

SAMPLE_RATE = 16_000
BYTES_PER_SAMPLE = 4
COOPMAT2_SWITCH = "GGML_VK_DISABLE_COOPMAT2"


@dataclass(frozen=True)
class Load:
    model_path: str
    backend: str
    threads: int


@dataclass(frozen=True)
class WarmUp:
    """Transcribe silences of these lengths: the real encode that proves a
    device, and what pays for the GPU's shaders. ggml picks shaders by the size
    of the tensors, so one length only builds the ones that length needs."""

    seconds: tuple[int, ...]


@dataclass(frozen=True)
class Run:
    pcm: bytes
    vocabulary: tuple[str, ...] = ()


@dataclass(frozen=True)
class Unload:
    """Close the model and exit. Not answered."""


@dataclass(frozen=True)
class Loaded:
    """Where the model landed, as the runtime reports it."""

    backend: str
    device: str


@dataclass(frozen=True)
class Transcript:
    text: str


@dataclass(frozen=True)
class Failed:
    error: str


Request = Load | WarmUp | Run | Unload
Reply = Loaded | Transcript | Failed


class _Runtime:
    def __init__(self) -> None:
        self._model = None
        self._session = None

    def answer(self, request: Request) -> Reply:
        try:
            if isinstance(request, Load):
                return self._load(request)
            if isinstance(request, WarmUp):
                return self._warm_up(request)
            if isinstance(request, Run):
                return self._run(request)
        except Exception as exc:
            return Failed(f"{type(exc).__name__}: {exc}")
        return Failed(f"unknown request {type(request).__name__}")

    def _load(self, request: Load) -> Loaded:
        os.environ.setdefault(COOPMAT2_SWITCH, "1")
        import transcribe_cpp

        transcribe_cpp.set_log_callback(None)
        self.close()
        self._model = transcribe_cpp.Model(request.model_path,
                                           backend=request.backend)
        self._session = self._model.session(n_threads=request.threads)
        device = self._model.device
        return Loaded(device.kind, device.description)

    def _warm_up(self, request: WarmUp) -> Transcript:
        for seconds in request.seconds:
            self._run(Run(bytes(seconds * SAMPLE_RATE * BYTES_PER_SAMPLE)))
        return Transcript("")

    def _run(self, request: Run) -> Transcript:
        if self._session is None:
            raise RuntimeError("no model is loaded")
        result = self._session.run(request.pcm, language="en",
                                   vocabulary=list(request.vocabulary) or None)
        return Transcript(result.text.strip())

    def close(self) -> None:
        session, self._session = self._session, None
        model, self._model = self._model, None
        if session is not None:
            session.close()
        if model is not None:
            model.close()


def serve(conn: Connection) -> None:
    """Answer requests until told to unload or until the other end is gone."""
    from . import platform

    signal.signal(signal.SIGINT, signal.SIG_IGN)
    platform.current().desktop.keep_full_speed()
    runtime = _Runtime()
    try:
        while True:
            request = conn.recv()
            if isinstance(request, Unload):
                return
            conn.send(runtime.answer(request))
    except (EOFError, OSError):
        return
    finally:
        runtime.close()
