"""The Windows platform: every Win32-touching primitive, behind the seam.

Only the `current()` factory imports this module, and only on Windows —
`winreg` and the LP64-vs-LLP64 struct trap (#129) never load anywhere else.
Moved here, not re-exported: `cadent.winput`, `cadent.autostart`, the
clipboard privates in `inject.py`, the foreground probes, the pynput wiring
in `hotkey.py`, the hardware probes and the named mutex all died as import
paths (ADR 0005).
"""

from __future__ import annotations

import ctypes
import dataclasses
import logging
import os
import sys
import threading
import winreg
from collections.abc import Callable
from ctypes import wintypes
from pathlib import Path
from typing import NamedTuple

from .. import config
from .base import Platform
from .keycodes import VK_ALT, VK_CONTROL, VK_LWIN, VK_RWIN, VK_SHIFT
from .portable import PORTABLE_CAPABILITIES

log = logging.getLogger(__name__)

INPUT_KEYBOARD = 1
KEYEVENTF_KEYUP = 0x0002
KEYEVENTF_UNICODE = 0x0004
MENU_MASK_VK = 0xFF

MODIFIER_VKS = (VK_SHIFT, VK_CONTROL, VK_ALT, VK_LWIN, VK_RWIN)

_ULONG_PTR = ctypes.POINTER(ctypes.c_ulong)


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [("wVk", wintypes.WORD), ("wScan", wintypes.WORD),
                ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD),
                ("dwExtraInfo", _ULONG_PTR)]


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [("dx", wintypes.LONG), ("dy", wintypes.LONG),
                ("mouseData", wintypes.DWORD), ("dwFlags", wintypes.DWORD),
                ("time", wintypes.DWORD), ("dwExtraInfo", _ULONG_PTR)]


class HARDWAREINPUT(ctypes.Structure):
    _fields_ = [("uMsg", wintypes.DWORD), ("wParamL", wintypes.WORD),
                ("wParamH", wintypes.WORD)]


class INPUT(ctypes.Structure):
    class _U(ctypes.Union):
        _fields_ = [("ki", KEYBDINPUT), ("mi", MOUSEINPUT), ("hi", HARDWAREINPUT)]
    _anonymous_ = ("u",)
    _fields_ = [("type", wintypes.DWORD), ("u", _U)]


class KeyEvent(NamedTuple):
    vk: int
    scan: int
    flags: int


def _send(events: list[KeyEvent]) -> int:
    inputs = []
    for event in events:
        inp = INPUT(type=INPUT_KEYBOARD)
        inp.ki = KEYBDINPUT(event.vk, event.scan, event.flags, 0, None)
        inputs.append(inp)
    arr = (INPUT * len(inputs))(*inputs)
    sent = ctypes.windll.user32.SendInput(len(inputs), arr, ctypes.sizeof(INPUT))
    if sent != len(inputs):
        log.debug("SendInput short send: %d/%d, GetLastError=%d",
                  sent, len(inputs), ctypes.windll.kernel32.GetLastError())
    return sent


class Win32Keyboard:
    def send_text_units(self, units: list[int]) -> bool:
        """KEYEVENTF_UNICODE down/up per UTF-16 unit. False on a short send."""
        events: list[KeyEvent] = []
        for unit in units:
            events.append(KeyEvent(0, unit, KEYEVENTF_UNICODE))
            events.append(KeyEvent(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP))
        return _send(events) == len(events)

    def send_chord(self, keys: list[int]) -> None:
        events = [KeyEvent(vk, 0, 0) for vk in keys]
        events += [KeyEvent(vk, 0, KEYEVENTF_KEYUP) for vk in reversed(keys)]
        _send(events)

    def send_mask_key(self) -> None:
        """Dummy VK down/up — the MenuMaskKey technique."""
        _send([KeyEvent(MENU_MASK_VK, 0, 0),
               KeyEvent(MENU_MASK_VK, 0, KEYEVENTF_KEYUP)])

    def modifiers_down(self) -> bool:
        return any(ctypes.windll.user32.GetAsyncKeyState(vk) & 0x8000
                   for vk in MODIFIER_VKS)


CF_UNICODETEXT = 13
_EXCLUDE_FORMAT_NAME = "ExcludeClipboardContentFromMonitorProcessing"


def _open_clipboard_retrying(attempts: int = 10, delay_s: float = 0.05) -> None:
    import time

    for _ in range(attempts):
        if ctypes.windll.user32.OpenClipboard(None):
            return
        time.sleep(delay_s)
    raise OSError("could not open clipboard")


class Win32Clipboard:
    def get_text(self) -> str | None:
        user32, kernel32 = ctypes.windll.user32, ctypes.windll.kernel32
        user32.GetClipboardData.restype = ctypes.c_void_p
        _open_clipboard_retrying()
        try:
            if not user32.IsClipboardFormatAvailable(CF_UNICODETEXT):
                return None
            handle = user32.GetClipboardData(CF_UNICODETEXT)
            if not handle:
                return None
            kernel32.GlobalLock.restype = ctypes.c_void_p
            ptr = kernel32.GlobalLock(ctypes.c_void_p(handle))
            if not ptr:
                return None
            try:
                return ctypes.wstring_at(ptr)
            finally:
                kernel32.GlobalUnlock(ctypes.c_void_p(handle))
        finally:
            user32.CloseClipboard()

    def set_text(self, text: str, exclude_from_history: bool) -> None:
        user32, kernel32 = ctypes.windll.user32, ctypes.windll.kernel32
        GMEM_MOVEABLE = 0x0002
        kernel32.GlobalAlloc.restype = ctypes.c_void_p
        kernel32.GlobalLock.restype = ctypes.c_void_p

        _open_clipboard_retrying()
        try:
            user32.EmptyClipboard()

            data = text.encode("utf-16-le") + b"\x00\x00"
            handle = kernel32.GlobalAlloc(GMEM_MOVEABLE, len(data))
            ptr = kernel32.GlobalLock(ctypes.c_void_p(handle))
            ctypes.memmove(ptr, data, len(data))
            kernel32.GlobalUnlock(ctypes.c_void_p(handle))
            user32.SetClipboardData(CF_UNICODETEXT, ctypes.c_void_p(handle))

            if exclude_from_history:
                fmt = user32.RegisterClipboardFormatW(_EXCLUDE_FORMAT_NAME)
                if fmt:
                    zero = (0).to_bytes(4, "little")
                    h2 = kernel32.GlobalAlloc(GMEM_MOVEABLE, len(zero))
                    p2 = kernel32.GlobalLock(ctypes.c_void_p(h2))
                    ctypes.memmove(p2, zero, len(zero))
                    kernel32.GlobalUnlock(ctypes.c_void_p(h2))
                    user32.SetClipboardData(fmt, ctypes.c_void_p(h2))
        finally:
            user32.CloseClipboard()

    def sequence_number(self) -> int:
        return ctypes.windll.user32.GetClipboardSequenceNumber()


class Win32FocusedApp:
    def name(self) -> str:
        """Executable name of the foreground window's process."""
        try:
            import psutil

            hwnd = ctypes.windll.user32.GetForegroundWindow()
            pid = wintypes.DWORD()
            ctypes.windll.user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            return psutil.Process(pid.value).name()
        except Exception:
            return "unknown"

    def window_rect(self) -> tuple[int, int, int, int] | None:
        try:
            hwnd = ctypes.windll.user32.GetForegroundWindow()
            if not hwnd:
                return None
            rect = wintypes.RECT()
            if not ctypes.windll.user32.GetWindowRect(hwnd, ctypes.byref(rect)):
                return None
            return (rect.left, rect.top, rect.right, rect.bottom)
        except Exception:
            return None

    def injection_blocked(self) -> str | None:
        """Elevated foreground under UIPI: both SendInput and a synthetic
        paste chord are silently swallowed, so failure would look like
        success. Never block injection on a failed pre-flight."""
        try:
            if ctypes.windll.shell32.IsUserAnAdmin():
                return None

            user32, kernel32, advapi32 = (ctypes.windll.user32, ctypes.windll.kernel32,
                                          ctypes.windll.advapi32)
            hwnd = user32.GetForegroundWindow()
            if not hwnd:
                return None
            pid = wintypes.DWORD()
            user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
            handle = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,
                                          False, pid.value)
            blocked = "focused window is elevated (admin)"
            if not handle:
                ERROR_ACCESS_DENIED = 5
                return blocked if kernel32.GetLastError() == ERROR_ACCESS_DENIED else None
            try:
                TOKEN_QUERY = 0x0008
                token = wintypes.HANDLE()
                if not advapi32.OpenProcessToken(handle, TOKEN_QUERY, ctypes.byref(token)):
                    return blocked
                try:
                    TokenElevation = 20
                    elevation = wintypes.DWORD()
                    size = wintypes.DWORD()
                    ok = advapi32.GetTokenInformation(
                        token, TokenElevation, ctypes.byref(elevation),
                        ctypes.sizeof(elevation), ctypes.byref(size))
                    return blocked if bool(ok) and elevation.value != 0 else None
                finally:
                    kernel32.CloseHandle(token)
            finally:
                kernel32.CloseHandle(handle)
        except Exception:
            return None

    def permission_granted(self) -> bool:
        return True

    def running_apps(self) -> list[tuple[str, str]]:
        return []

    def display_name(self, identity: str) -> str | None:
        return None


_WM_KEYDOWN = 0x0100
_WM_SYSKEYDOWN = 0x0104
_LLKHF_INJECTED = 0x10


class Win32HotkeyTap:
    """WH_KEYBOARD_LL via pynput, pass-through. The filter only forwards —
    LL hooks that block past the OS timeout get silently removed."""

    def __init__(self) -> None:
        self._listener = None

    def start(self, on_event, chords: tuple[str, ...] = ()) -> None:
        if self._listener is not None:
            return
        from pynput import keyboard

        def win32_event_filter(msg: int, data) -> bool:
            on_event(data.vkCode, msg in (_WM_KEYDOWN, _WM_SYSKEYDOWN),
                     bool(data.flags & _LLKHF_INJECTED))
            return True

        self._listener = keyboard.Listener(win32_event_filter=win32_event_filter)
        self._listener.start()

    def stop(self) -> None:
        if self._listener is not None:
            self._listener.stop()
            self._listener = None

    def bindings(self) -> dict[str, str]:
        return {}


D3D_FEATURE_LEVEL_11_0 = 0xB000
S_OK = 0
S_FALSE = 1


class Win32Hardware:
    def cuda_total_memory(self) -> float | None:
        """Total VRAM in GB via the CUDA driver API, or None.

        Honest caveat: `cuDeviceTotalMem` is *total* VRAM, not free. Acceptable
        because stt.py's encode probe already falls back to CPU int8 at load
        time, so an over-optimistic suggestion self-corrects.
        """
        try:
            cuda = ctypes.WinDLL("nvcuda.dll")
            if cuda.cuInit(0) != 0:
                return None
            device = ctypes.c_int()
            if cuda.cuDeviceGet(ctypes.byref(device), 0) != 0:
                return None
            total = ctypes.c_size_t()
            get_mem = getattr(cuda, "cuDeviceTotalMem_v2", None) or cuda.cuDeviceTotalMem
            if get_mem(ctypes.byref(total), device) != 0:
                return None
            return total.value / (1024 ** 3)
        except Exception:
            log.debug("CUDA driver probe failed", exc_info=True)
            return None

    def dx12_gpu_present(self) -> bool:
        """Can a Direct3D 12 device be created? The gate for the Parakeet
        engine — DirectML is happy on AMD and Intel GPUs too (#72). A null
        riid and null out-pointer ask whether D3D12 *would* create a device;
        S_FALSE means yes, and leaves nothing to release."""
        try:
            create = ctypes.WinDLL("d3d12.dll").D3D12CreateDevice
            create.restype = ctypes.c_long
            create.argtypes = (ctypes.c_void_p, ctypes.c_uint,
                               ctypes.c_void_p, ctypes.c_void_p)
            return create(None, D3D_FEATURE_LEVEL_11_0, None, None) in (S_OK, S_FALSE)
        except Exception:
            log.debug("Direct3D 12 probe failed", exc_info=True)
            return False

    def processor_name(self) -> str:
        try:
            key = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"
            with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, key) as handle:
                return str(winreg.QueryValueEx(handle, "ProcessorNameString")[0]).strip()
        except Exception:
            log.debug("ProcessorNameString read failed", exc_info=True)
            return ""

    def nvidia_driver_present(self) -> bool:
        """nvcuda.dll ships with every NVIDIA driver — loadable means GPU
        hardware."""
        try:
            ctypes.WinDLL("nvcuda.dll")
            return True
        except OSError:
            return False

    def cuda_driver_version(self) -> int | None:
        return None

    def metal_gpu_present(self) -> bool:
        return False


RUN_KEY = r"Software\Microsoft\Windows\CurrentVersion\Run"
VALUE_NAME = "Cadent"


class Win32Autostart:
    """Run-at-login: the Cadent value under HKCU's Run key (M3 charter 5).

    `key_path` is parameterized so tests write to a throwaway subkey and never
    touch the real Run key.
    """

    def __init__(self, key_path: str = RUN_KEY) -> None:
        self._key_path = key_path

    def run_command(self) -> str:
        """What the OS runs at login: the installed exe when packaged, else the
        dev entrypoint (pythonw so no console window flashes up)."""
        if getattr(sys, "frozen", False):
            return f'"{sys.executable}"'
        pythonw = Path(sys.executable).with_name("pythonw.exe")
        interpreter = pythonw if pythonw.exists() else Path(sys.executable)
        return f'"{interpreter}" -m cadent'

    def set_enabled(self, enabled: bool, command: str | None = None) -> None:
        with winreg.CreateKeyEx(winreg.HKEY_CURRENT_USER, self._key_path, 0,
                                winreg.KEY_SET_VALUE) as key:
            if enabled:
                winreg.SetValueEx(key, VALUE_NAME, 0, winreg.REG_SZ,
                                  command or self.run_command())
            else:
                try:
                    winreg.DeleteValue(key, VALUE_NAME)
                except FileNotFoundError:
                    pass

    def is_enabled(self) -> bool:
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, self._key_path) as key:
                winreg.QueryValueEx(key, VALUE_NAME)
            return True
        except FileNotFoundError:
            return False


_MUTEX_NAME = "Local\\Cadent-single-instance"


class Win32SingleInstance:
    def acquire(self) -> bool:
        """Named-mutex guard; the OS releases it on process death."""
        ERROR_ALREADY_EXISTS = 183
        ctypes.windll.kernel32.CreateMutexW(None, False, _MUTEX_NAME)
        return ctypes.windll.kernel32.GetLastError() != ERROR_ALREADY_EXISTS

    def serve_second_launch(self, on_launch: Callable[[], None]) -> None:
        pass


_kernel32 = ctypes.WinDLL("kernel32")
_advapi32 = ctypes.WinDLL("advapi32")

_kernel32.CreateEventW.argtypes = (wintypes.LPVOID, wintypes.BOOL,
                                   wintypes.BOOL, wintypes.LPCWSTR)
_kernel32.CreateEventW.restype = wintypes.HANDLE
_kernel32.ResetEvent.argtypes = (wintypes.HANDLE,)
_kernel32.ResetEvent.restype = wintypes.BOOL
_kernel32.SetEvent.argtypes = (wintypes.HANDLE,)
_kernel32.SetEvent.restype = wintypes.BOOL
_kernel32.CloseHandle.argtypes = (wintypes.HANDLE,)
_kernel32.CloseHandle.restype = wintypes.BOOL
_kernel32.WaitForMultipleObjects.argtypes = (wintypes.DWORD,
                                             ctypes.POINTER(wintypes.HANDLE),
                                             wintypes.BOOL, wintypes.DWORD)
_kernel32.WaitForMultipleObjects.restype = wintypes.DWORD
_advapi32.RegNotifyChangeKeyValue.argtypes = (wintypes.HKEY, wintypes.BOOL,
                                              wintypes.DWORD, wintypes.HANDLE,
                                              wintypes.BOOL)
_advapi32.RegNotifyChangeKeyValue.restype = wintypes.LONG


_REG_NOTIFY_CHANGE_LAST_SET = 0x00000004
_WAIT_OBJECT_0 = 0
_INFINITE = 0xFFFFFFFF
_PERSONALIZE_KEY = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize"


class _TrayInkWatcher:
    def __init__(self, on_change: Callable[[], None]) -> None:
        self._on_change = on_change
        self._stop_handle = _kernel32.CreateEventW(None, True, False, None)
        self._handle_lock = threading.Lock()
        self._handle_closed = False
        self._thread = threading.Thread(target=self._run, daemon=True,
                                        name="cadent-tray-ink")

    def start(self) -> bool:
        if not self._stop_handle:
            log.debug("CreateEventW failed (%s); the tray ink will not follow "
                      "the taskbar", ctypes.windll.kernel32.GetLastError())
            return False
        self._thread.start()
        return True

    def alive(self) -> bool:
        return self._thread.is_alive()

    def stop(self) -> None:
        with self._handle_lock:
            if not self._handle_closed:
                _kernel32.SetEvent(self._stop_handle)
        self._thread.join(timeout=1.0)

    def _close_stop_handle(self) -> None:
        with self._handle_lock:
            self._handle_closed = True
            _kernel32.CloseHandle(self._stop_handle)

    def _run(self) -> None:
        try:
            self._wait_for_changes()
        finally:
            self._close_stop_handle()

    def _wait_for_changes(self) -> None:
        try:
            key = winreg.OpenKey(winreg.HKEY_CURRENT_USER, _PERSONALIZE_KEY)
        except OSError:
            log.debug("no Personalize key to watch; the tray ink will not "
                      "follow the taskbar", exc_info=True)
            return
        with key:
            event = _kernel32.CreateEventW(None, True, False, None)
            if not event:
                log.debug("CreateEventW failed (%s)",
                          ctypes.windll.kernel32.GetLastError())
                return
            handles = (wintypes.HANDLE * 2)(wintypes.HANDLE(event),
                                            wintypes.HANDLE(self._stop_handle))
            try:
                while True:
                    _kernel32.ResetEvent(event)
                    status = _advapi32.RegNotifyChangeKeyValue(
                        wintypes.HKEY(int(key)), False,
                        _REG_NOTIFY_CHANGE_LAST_SET, wintypes.HANDLE(event),
                        True)
                    if status != 0:
                        log.debug("RegNotifyChangeKeyValue failed (%s)", status)
                        return
                    if _kernel32.WaitForMultipleObjects(
                            2, handles, False, _INFINITE) != _WAIT_OBJECT_0:
                        return
                    self._on_change()
            except Exception:
                log.debug("tray ink watch ended", exc_info=True)
            finally:
                _kernel32.CloseHandle(event)


def _colorref_to_hex(bgr: int) -> str:
    r, g, b = bgr & 0xFF, (bgr >> 8) & 0xFF, (bgr >> 16) & 0xFF
    return f"#{r:02x}{g:02x}{b:02x}"


def _is_cadent_file(path: Path) -> bool:
    try:
        resolved = path.resolve(strict=True)
        return resolved.is_file() and resolved.is_relative_to(
            config.DATA_DIR.resolve())
    except (OSError, RuntimeError):
        return False


_PROCESS_POWER_THROTTLING = 4
_THROTTLING_VERSION = 1
_THROTTLE_EXECUTION_SPEED = 1


class _PowerThrottlingState(ctypes.Structure):
    _fields_ = [("Version", wintypes.ULONG), ("ControlMask", wintypes.ULONG),
                ("StateMask", wintypes.ULONG)]


def _refuse_power_throttling() -> None:
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel32.GetCurrentProcess.restype = wintypes.HANDLE
    kernel32.SetProcessInformation.argtypes = [
        wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
    state = _PowerThrottlingState(_THROTTLING_VERSION, _THROTTLE_EXECUTION_SPEED, 0)
    if not kernel32.SetProcessInformation(
            kernel32.GetCurrentProcess(), _PROCESS_POWER_THROTTLING,
            ctypes.byref(state), ctypes.sizeof(state)):
        raise ctypes.WinError(ctypes.get_last_error())


class Win32Desktop:
    def register_identity(self) -> None:
        pass

    def __init__(self) -> None:
        self._ink_watcher: _TrayInkWatcher | None = None

    def open_path(self, path: Path) -> None:
        if not _is_cadent_file(path):
            log.debug("not opening %s: not a Cadent-owned file", path)
            return
        try:
            os.startfile(path)
        except OSError:
            log.debug("startfile failed for %s", path, exc_info=True)

    def request_permission(self) -> None:
        pass

    def keep_full_speed(self) -> None:
        try:
            _refuse_power_throttling()
        except OSError:
            log.warning("could not opt out of power throttling", exc_info=True)

    def text_scale_factor(self) -> float:
        """Windows' accessibility **Text size** setting (100-225%) as a
        multiplier. Honoured by no Qt mechanism at all, so the registry is
        the only route; an absent value means 100%."""
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER,
                                r"SOFTWARE\Microsoft\Accessibility") as handle:
                percent = int(winreg.QueryValueEx(handle, "TextScaleFactor")[0])
        except Exception:
            return 1.0
        return max(1.0, min(percent / 100, 2.25))

    def high_contrast(self) -> bool:
        """SPI_GETHIGHCONTRAST fallback for Qt below 6.10, which the >=6.8
        floor permits."""
        try:
            class HIGHCONTRAST(ctypes.Structure):
                _fields_ = [("cbSize", wintypes.UINT), ("dwFlags", wintypes.DWORD),
                            ("lpszDefaultScheme", wintypes.LPWSTR)]

            SPI_GETHIGHCONTRAST = 0x0042
            HCF_HIGHCONTRASTON = 0x00000001
            info = HIGHCONTRAST()
            info.cbSize = ctypes.sizeof(HIGHCONTRAST)
            ok = ctypes.windll.user32.SystemParametersInfoW(
                SPI_GETHIGHCONTRAST, info.cbSize, ctypes.byref(info), 0)
            return bool(ok) and bool(info.dwFlags & HCF_HIGHCONTRASTON)
        except Exception:
            log.debug("SPI_GETHIGHCONTRAST probe failed", exc_info=True)
            return False

    def animations_enabled(self) -> bool:
        """Windows' "Show animations" setting (§4.6): when off, fades and
        tweens snap — but the meter keeps animating, because it is
        information, not decoration. That policy stays portable in overlay
        code; this is only the fact."""
        try:
            SPI_GETCLIENTAREAANIMATION = 0x1042
            enabled = ctypes.c_int(1)
            ctypes.windll.user32.SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION, 0, ctypes.byref(enabled), 0)
            return bool(enabled.value)
        except Exception:
            return True

    def tray_ink(self) -> str:
        """Black on a light taskbar, white on a dark one — and whatever the
        contrast theme draws text with when one is on."""
        if self.high_contrast():
            try:
                COLOR_WINDOWTEXT = 8
                bgr = int(ctypes.windll.user32.GetSysColor(COLOR_WINDOWTEXT))
                return _colorref_to_hex(bgr)
            except Exception:
                log.debug("GetSysColor(COLOR_WINDOWTEXT) failed", exc_info=True)
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER,
                                _PERSONALIZE_KEY) as handle:
                light = int(winreg.QueryValueEx(
                    handle, "SystemUsesLightTheme")[0])
        except Exception:
            light = 0
        return "#000000" if light else "#ffffff"

    def watch_tray_ink(self, on_change: Callable[[], None]) -> None:
        if self._ink_watcher is not None and self._ink_watcher.alive():
            return
        watcher = _TrayInkWatcher(on_change)
        if watcher.start():
            self._ink_watcher = watcher

    def stop_watching_tray_ink(self) -> None:
        watcher, self._ink_watcher = self._ink_watcher, None
        if watcher is not None:
            watcher.stop()


CAPABILITIES = dataclasses.replace(
    PORTABLE_CAPABILITIES,
    theme_subtitle="Follows your Windows app colour mode",
    high_contrast_reason=("Windows is using a contrast theme, so Cadent is "
                          "following your system colours"),
)


def create() -> Platform:
    return Platform(
        capabilities=CAPABILITIES,
        keyboard=Win32Keyboard(),
        clipboard=Win32Clipboard(),
        focused_app=Win32FocusedApp(),
        hotkey_tap=Win32HotkeyTap(),
        hardware=Win32Hardware(),
        autostart=Win32Autostart(),
        single_instance=Win32SingleInstance(),
        desktop=Win32Desktop(),
    )
