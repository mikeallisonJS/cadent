"""Win32 adapter internals — platform-skipped per ADR 0005; they run on Windows CI."""

import ctypes
import subprocess
import sys
from ctypes import wintypes

import pytest

pytest.importorskip("winreg", reason="Win32 adapter internals")

from cadent import config
from cadent.platform import win32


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


def test_a_process_can_opt_out_of_power_throttling():
    """Run in a child: the setting belongs to a process, and pytest's is not
    this test's to change."""
    script = (
        "import ctypes\n"
        "from cadent.platform import win32\n"
        "win32.Win32Desktop().keep_full_speed()\n"
        "state = win32._PowerThrottlingState(win32._THROTTLING_VERSION, 0, 0)\n"
        "k = ctypes.WinDLL('kernel32')\n"
        "k.GetCurrentProcess.restype = ctypes.c_void_p\n"
        "k.GetProcessInformation.argtypes = [ctypes.c_void_p, ctypes.c_int,"
        " ctypes.c_void_p, ctypes.c_ulong]\n"
        "assert k.GetProcessInformation(k.GetCurrentProcess(),"
        " win32._PROCESS_POWER_THROTTLING, ctypes.byref(state), ctypes.sizeof(state))\n"
        "print(state.ControlMask, state.StateMask)\n")
    out = subprocess.run([sys.executable, "-c", script], capture_output=True,
                         text=True, check=True)
    assert out.stdout.split() == ["1", "0"]


def test_a_refused_opt_out_does_not_stop_the_app(monkeypatch):
    def refuse():
        raise PermissionError(5, "Access is denied")

    monkeypatch.setattr(win32, "_refuse_power_throttling", refuse)
    win32.Win32Desktop().keep_full_speed()
