"""Microphone capture: start on hotkey press, stop on release, return 16 kHz mono float32.

Two shapes, because the app asks the microphone two different questions.
`Recorder` is push-to-talk and buffers what it hears. `LevelMonitor` answers
"is this the right microphone?" — a level with no recording, while nobody is
holding anything — which the recorder cannot do, because it only has a level
while it is capturing a dictation.
"""

from __future__ import annotations

import logging
import threading
from collections.abc import Callable

import numpy as np
import sounddevice as sd

log = logging.getLogger(__name__)


class Recorder:
    """Push-to-talk recorder. start() on keydown, stop() on keyup -> np.ndarray."""

    def __init__(self, sample_rate: int = 16_000, device: str | None = None,
                 max_seconds: int = 120) -> None:
        self.sample_rate = sample_rate
        self.device = device
        self.max_seconds = max_seconds
        self._chunks: list[np.ndarray] = []
        self._stream: sd.InputStream | None = None
        self._lock = threading.Lock()
        self.level: float = 0.0

    def _callback(self, indata: np.ndarray, frames: int, time_info, status) -> None:
        with self._lock:
            if sum(len(c) for c in self._chunks) < self.max_seconds * self.sample_rate:
                self._chunks.append(indata[:, 0].copy())
                self.level = float(np.sqrt(np.mean(indata[:, 0] ** 2)))

    def start(self) -> None:
        with self._lock:
            self._chunks = []
        try:
            self._stream = self._open(self.device)
        except Exception:
            if self.device is None:
                raise
            self._stream = self._open(None)
        self._stream.start()

    def _open(self, device: str | None) -> sd.InputStream:
        return sd.InputStream(
            samplerate=self.sample_rate,
            channels=1,
            dtype="float32",
            device=device,
            callback=self._callback,
        )

    def stop(self) -> np.ndarray:
        if self._stream is not None:
            self._stream.stop()
            self._stream.close()
            self._stream = None
        with self._lock:
            if not self._chunks:
                return np.zeros(0, dtype=np.float32)
            return np.concatenate(self._chunks)

    @staticmethod
    def list_devices() -> list[dict]:
        return [d for d in sd.query_devices() if d.get("max_input_channels", 0) > 0]


def _default_spawn(fn: Callable[[], None]) -> None:
    threading.Thread(target=fn, name="cadent-level-monitor", daemon=True).start()


class LevelMonitor:
    """A live input level, buffering nothing.

    Opened while the wizard's microphone page is showing and closed when it
    leaves, so speaking answers "is this the right microphone?" on the spot.
    Deliberately not a mode on `Recorder`: this keeps no audio at all, which
    is the property that makes it safe to hold open on a settings page.

    Every failure lands on a flat meter rather than an exception. No mic, a
    device held exclusively by something else, an unplugged headset still
    named in `config.json` — none of them is worth taking the wizard down
    for, and a flat meter is what the user would see in those cases anyway.

    Opening the device happens off the caller's thread. The first open can
    take CoreAudio a while, and on macOS it is what raises the microphone
    permission prompt, so `start`, `stop` and `resume` only record what is
    wanted and return; a reconcile pass opens or closes the stream until it
    matches, and the meter reads flat until the device is live. `suspend` is
    the one call that waits, because a dictation must not open the recorder
    until the meter has let go of the device — including an open that was
    still in flight when the hotkey went down.
    """

    def __init__(self, sample_rate: int = 16_000,
                 spawn: Callable[[Callable[[], None]], None] = _default_spawn) -> None:
        self.sample_rate = sample_rate
        self._spawn = spawn
        self._stream: sd.InputStream | None = None
        self._lock = threading.Lock()
        self._io = threading.Lock()
        self._state = threading.Condition()
        self._device: str | None = None
        self._wanted = False
        self._suspended = False
        self._requested = 0
        self._applied = 0
        self.level: float = 0.0

    def _callback(self, indata: np.ndarray, frames: int, time_info, status) -> None:
        with self._lock:
            self.level = float(np.sqrt(np.mean(indata[:, 0] ** 2)))

    def start(self, device: str | None) -> None:
        """Listen to `device`, replacing whatever was open before."""
        with self._state:
            self._device = device
            self._wanted = True
            self._requested += 1
        self._spawn(self._reconcile)

    def suspend(self) -> None:
        """Yield the device, remembering that a meter still wants it.

        A dictation takes the microphone the moment the hotkey goes down, on
        the hotkey worker thread and *before* anything is emitted — so the
        settings meter has to let go on the way in rather than in response to
        a signal that arrives after the recorder already opened the device.
        Returns once the device is released; a meter started while suspended
        waits for `resume`.
        """
        with self._state:
            self._suspended = True
            self._requested += 1
            generation = self._requested
        self._spawn(self._reconcile)
        with self._state:
            self._state.wait_for(lambda: self._applied >= generation)

    def resume(self) -> None:
        """Take it back, unless the meter has since been stopped outright."""
        with self._state:
            if not self._suspended:
                return
            self._suspended = False
            if not self._wanted:
                return
            self._requested += 1
        self._spawn(self._reconcile)

    def _reconcile(self) -> None:
        with self._io:
            while True:
                with self._state:
                    if self._applied == self._requested:
                        return
                    generation = self._requested
                    device = self._device
                    listen = self._wanted and not self._suspended
                try:
                    self._close()
                    if listen:
                        self._listen(device)
                finally:
                    with self._state:
                        self._applied = generation
                        self._state.notify_all()

    def _listen(self, device: str | None) -> None:
        try:
            self._stream = self._open(device)
        except Exception:
            if device is None:
                log.debug("no input device to monitor", exc_info=True)
                return
            try:
                self._stream = self._open(None)
            except Exception:
                log.debug("no input device to monitor", exc_info=True)
                return
        self._stream.start()

    def _open(self, device: str | None) -> sd.InputStream:
        return sd.InputStream(
            samplerate=self.sample_rate,
            channels=1,
            dtype="float32",
            device=device,
            callback=self._callback,
        )

    def stop(self) -> None:
        """Done with the microphone — the pane closed, the page moved on."""
        with self._state:
            self._wanted = False
            self._requested += 1
        self._spawn(self._reconcile)

    def _close(self) -> None:
        if self._stream is not None:
            self._stream.stop()
            self._stream.close()
            self._stream = None
        with self._lock:
            self.level = 0.0
