"""Which download is current for each thing being fetched.

One handle per `what`. A new request supersedes the one running, a worker that
finishes only lets go of a handle that is still its own, and a claim fails when
someone else already holds the slot.
"""

from __future__ import annotations

from collections.abc import Callable, Iterator
from contextlib import contextmanager

from .downloads import Download, Progress


class DownloadRegistry:
    def __init__(self, on_progress: Callable[[str, Progress], None],
                 on_started: Callable[[str], None],
                 on_finished: Callable[[str], None]) -> None:
        self._on_progress = on_progress
        self._on_started = on_started
        self._on_finished = on_finished
        self._current: dict[str, Download] = {}

    def register(self, what: str) -> Download:
        superseded = self._current.get(what)
        if superseded is not None:
            superseded.supersede()
        download = self._new(what)
        self._current[what] = download
        return download

    def claim(self, what: str) -> Download | None:
        download = self._new(what)
        return download if self._current.setdefault(what, download) is download else None

    def release_if_current(self, what: str, download: Download) -> bool:
        if self._current.get(what) is not download:
            return False
        del self._current[what]
        return True

    def get(self, what: str) -> Download | None:
        return self._current.get(what)

    def __contains__(self, what: str) -> bool:
        return what in self._current

    def __len__(self) -> int:
        return len(self._current)

    @contextmanager
    def watching(self, what: str,
                 download: Download | None = None) -> Iterator[Download]:
        own = download is None
        if own:
            download = self.register(what)
        self._on_started(what)
        try:
            yield download
        finally:
            if own:
                self.release_if_current(what, download)
            self._on_finished(what)

    def _new(self, what: str) -> Download:
        return Download(lambda reading: self._on_progress(what, reading))
