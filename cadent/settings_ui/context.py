"""What every pane needs from the app, in one object.

Passing a context rather than a dozen constructor arguments keeps the panes
addable: a new pane declares what it uses, not what the window happens to
have on hand.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path

from .. import config as cfg
from ..config_store import ConfigStore
from ..theme.tokens import tokens


def _noop(*_args) -> None:
    return None


@dataclass
class PaneContext:
    store: ConfigStore
    tokens: dict = field(default_factory=lambda: tokens("dark"))
    devices: list[str] = field(default_factory=list)
    history: object | None = None
    vocab_path: Path = field(default_factory=lambda: cfg.VOCAB_PATH)
    snippets_path: Path = field(default_factory=lambda: cfg.SNIPPETS_PATH)
    config_path: Path = field(default_factory=lambda: cfg.CONFIG_PATH)
    applied: Callable[[str], None] = _noop
    request_theme: Callable[[str], None] = _noop
    request_move_overlay: Callable[[], None] = _noop
    request_wizard: Callable[[], None] = _noop
    capture_keys: Callable[[Callable[[int, bool], None]], Callable[[], None]] =         lambda _on_event: _noop
    mic_monitor: object | None = None
    dropped_hotwords: list[str] = field(default_factory=list)

    @property
    def config(self):
        return self.store.config

    def set(self, field_name: str, value: object = None, *,
            coalesce: bool = False) -> None:
        """Write one field and tell the app which engine it touched."""
        self.store.set(field_name, value, coalesce=coalesce)
        self.applied(field_name)
