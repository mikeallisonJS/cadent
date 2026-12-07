"""Win32 adapter internals — platform-skipped per ADR 0005; they run on Windows CI."""

import ctypes
from ctypes import wintypes

import pytest

pytest.importorskip("winreg", reason="Win32 adapter internals")

from cadent import config  # noqa: E402
from cadent.platform import win32  # noqa: E402


def test_kernel32_is_a_private_load_with_pointer_sized_handles():
    assert win32._kernel32 is not ctypes.windll.kernel32
    assert win32._kernel32.CloseHandle is not ctypes.windll.kernel32.CloseHandle
    assert ctypes.sizeof(wintypes.HANDLE) == ctypes.sizeof(ctypes.c_void_p)
    assert win32._kernel32.CreateEventW.restype is wintypes.HANDLE
    assert win32._kernel32.CloseHandle.argtypes == (wintypes.HANDLE,)
    assert win32._kernel32.SetEvent.argtypes == (wintypes.HANDLE,)


def test_colorref_decodes_bgr_to_rgb_hex():
    assert win32._colorref_to_hex(0x00332211) == "#112233"


def test_key_events_carry_names():
    event = win32.KeyEvent(1, 2, 3)
    assert (event.vk, event.scan, event.flags) == (1, 2, 3)


def test_open_path_refuses_anything_but_a_cadent_file(tmp_path, monkeypatch):
    opened = []
    monkeypatch.setattr(win32.os, "startfile", opened.append)
    monkeypatch.setattr(config, "DATA_DIR", tmp_path / "data")
    (tmp_path / "data").mkdir()
    owned = tmp_path / "data" / "config.json"
    owned.write_text("{}")
    outside = tmp_path / "other.txt"
    outside.write_text("x")
    desktop = win32.Win32Desktop()

    desktop.open_path(outside)
    desktop.open_path(tmp_path / "data")
    desktop.open_path(tmp_path / "data" / "missing.json")
    assert opened == []

    desktop.open_path(owned)
    assert opened == [owned]


def test_open_path_swallows_a_failed_startfile(tmp_path, monkeypatch):
    monkeypatch.setattr(config, "DATA_DIR", tmp_path)
    target = tmp_path / "config.json"
    target.write_text("{}")

    def fail(path):
        raise OSError("no handler")

    monkeypatch.setattr(win32.os, "startfile", fail)
    win32.Win32Desktop().open_path(target)


def test_a_watcher_that_exited_early_is_replaced(monkeypatch):
    def no_key(*args):
        raise OSError("no Personalize key")

    monkeypatch.setattr(win32.winreg, "OpenKey", no_key)
    desktop = win32.Win32Desktop()
    desktop.watch_tray_ink(lambda: None)
    first = desktop._ink_watcher
    first._thread.join(timeout=2.0)
    assert not first.alive()

    desktop.watch_tray_ink(lambda: None)
    assert desktop._ink_watcher is not first
    desktop.stop_watching_tray_ink()


def test_a_live_watcher_is_kept_and_stops_cleanly():
    desktop = win32.Win32Desktop()
    desktop.watch_tray_ink(lambda: None)
    watcher = desktop._ink_watcher
    desktop.watch_tray_ink(lambda: None)
    assert desktop._ink_watcher is watcher
    desktop.stop_watching_tray_ink()
    assert not watcher.alive()
