"""Global push-to-talk hotkey: portable policy over the platform's HotkeyTap.

The tap's callback only feeds the chord state machine and queues actions —
OS-level hooks that block past a timeout get silently removed, so no callback
work happens on the hook thread. A worker thread performs the callbacks.
Events are never suppressed; on Windows the Start menu is masked by injecting
a dummy VK while the chord is held, and the platform filters our own injected
events before they reach the state machine.
"""

from __future__ import annotations

import logging
import queue
import threading
import time
from collections.abc import Callable

from .chord import Action, ChordStateMachine, TapChord, parse_combo
from .platform import Capabilities, Platform

log = logging.getLogger(__name__)


def runnable_combo(combo: str, default: str, caps: Capabilities) -> str:
    """The chord this run binds. Where the desktop owns the shortcut it needs a
    key to name, so a modifier-only chord (one written under X11) gives way to
    the platform's default for the run — the config file is left as it is."""
    if not caps.chords_need_key:
        return combo
    modifiers = set(caps.keycode_table.groups.values())
    if any(group not in modifiers for group in parse_combo(combo, caps.keycode_table)):
        return combo
    return default


class PushToTalk:
    def __init__(self, combo: str, mode: str,
                 on_start: Callable[[], None],
                 on_stop: Callable[[], None],
                 on_discard: Callable[[], None],
                 min_hold_s: float = 0.2,
                 cleanup_combo: str | None = None,
                 on_cleanup_toggle: Callable[[], None] | None = None,
                 platform: Platform | None = None,
                 pause_combo: str | None = None,
                 on_pause_toggle: Callable[[], None] | None = None) -> None:
        if platform is None:
            from . import platform as platform_pkg

            platform = platform_pkg.current()
        self._tap = platform.hotkey_tap
        cleanup_combo = cleanup_combo if on_cleanup_toggle else None
        pause_combo = pause_combo if on_pause_toggle else None
        self._chords = (combo, cleanup_combo or "", pause_combo or "")
        self._keyboard = platform.keyboard
        self._cmd_keys = platform.capabilities.keycode_table.group_for("<cmd>") or frozenset()
        self._capture: Callable[[int, bool], None] | None = None
        self._sm = ChordStateMachine(combo, mode, min_hold_s)
        self._taps = [(TapChord(tap_combo), action)
                      for tap_combo, action in ((cleanup_combo, Action.CLEANUP_TOGGLE),
                                                (pause_combo, Action.PAUSE_TOGGLE))
                      if tap_combo]
        self._handlers = {
            Action.START: on_start,
            Action.STOP: on_stop,
            Action.DISCARD: on_discard,
            Action.MASK_MENU: self._keyboard.send_mask_key,
            Action.CLEANUP_TOGGLE: on_cleanup_toggle or (lambda: None),
            Action.PAUSE_TOGGLE: on_pause_toggle or (lambda: None),
        }
        self._queue: queue.Queue[Action | None] = queue.Queue()
        self._worker: threading.Thread | None = None
        self._running = False

    def capture(self, on_event: Callable[[int, bool], None]) -> None:
        """Divert raw key events to `on_event` instead of the chords, until
        `release_capture`. Settings ▸ Hotkeys records a chord this way (#63):
        the one hook the OS gives us keeps running, and the keys being
        recorded cannot start a dictation. Events arrive on the hook thread;
        the recorder marshals."""
        self._capture = on_event

    def release_capture(self) -> None:
        self._capture = None

    def _on_key_event(self, keycode: int, is_down: bool, injected: bool) -> None:
        if self._capture is not None:
            if injected:
                return
            self._capture(keycode, is_down)
            if is_down and keycode in self._cmd_keys:
                self._queue.put(Action.MASK_MENU)
            return
        for action in self._sm.on_event(keycode, is_down, injected, time.monotonic()):
            self._queue.put(action)
        for tap, action in self._taps:
            if tap.on_event(keycode, is_down, injected):
                self._queue.put(action)

    def _run_worker(self) -> None:
        while True:
            action = self._queue.get()
            if action is None:
                return
            try:
                self._handlers[action]()
            except Exception:
                log.exception("hotkey action %s failed", action)

    def start(self) -> None:
        if self._running:
            return
        self._running = True
        self._worker = threading.Thread(target=self._run_worker, daemon=True)
        self._worker.start()
        self._tap.start(self._on_key_event, chords=self._chords)

    def stop(self) -> None:
        if not self._running:
            return
        self._running = False
        self._tap.stop()
        if self._worker is not None:
            self._queue.put(None)
            self._worker = None
