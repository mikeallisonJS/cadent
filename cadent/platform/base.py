"""The platform seam: eight small protocols, a table of facts, one bundle.

Policy stays portable; platforms supply primitives and facts (ADR 0005).
Everything the rest of the app may know about an operating system is either
a method on one of these protocols or a field on `Capabilities` — UI,
settings, and wizard code decide what to *show* from the table alone, and no
`sys.platform` branch exists outside this package. A surface the table has
switched on may then ask the adapters live questions the table cannot hold
(#148: is the permission granted, what is running, what is this app called)
— the fact gates, the adapter answers.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping
from dataclasses import dataclass, field
from pathlib import Path
from typing import TYPE_CHECKING, Literal, Protocol

DEFAULT_COMBO = "<ctrl>+<cmd>"
DEFAULT_CLEANUP_COMBO = "<ctrl>+<shift>+<alt>"

if TYPE_CHECKING:
    from ..config import AppOverride


Tier = Literal["whole", "portal", "reduced"]
InjectionStrategy = Literal["type", "clipboard"]
InjectionRung = Literal["type", "paste"]


@dataclass(frozen=True)
class PermissionPreflight:
    """The one OS grant Cadent needs, and the words each surface renders for
    it (ADR 0012). A platform fact: cross-platform UI carries no permission
    copy of its own."""

    name: str
    banner: str
    wizard_body: str
    action_label: str
    waiting: str
    granted: str


@dataclass(frozen=True)
class KeycodeTable:
    """One OS's key namespace as plain data (#131): VK ints on Windows,
    Carbon/CGEvent ints on macOS — the two never mix in one table.

    `chord.parse_combo` and `inject.parse_paste_chord` consume it, so either
    OS's chord logic tests anywhere by passing the other table explicitly.
    """

    groups: Mapping[str, frozenset[int]]
    modifiers: Mapping[str, int]
    chars: Mapping[str, int]
    function_keys: Mapping[str, int]
    ord_fallback: bool = False
    sides: Mapping[str, tuple[int, int]] = field(default_factory=dict)

    def group_for(self, part: str) -> frozenset[int] | None:
        """The keycode group a combo part names, or None if unrecognized."""
        if part in self.groups:
            return self.groups[part]
        if part in self.chars:
            return frozenset({self.chars[part]})
        if part in self.function_keys:
            return frozenset({self.function_keys[part]})
        if self.ord_fallback and len(part) == 1:
            return frozenset({ord(part.upper())})
        return None

    def part_for(self, keycode: int, sided: bool = False) -> str | None:
        """The combo part a physical key writes — `group_for`'s inverse, for
        the chord recorder (#63). A modifier writes its either-side name
        unless `sided`, when it writes the side that was pressed. None for a
        key no chord can name (the recorder refuses it rather than guessing
        through `ord`, which is only ever right for A-Z and 0-9)."""
        for name, (left, right) in self.sides.items():
            if keycode in (left, right):
                if sided:
                    return f"<{'l' if keycode == left else 'r'}{name}>"
                return f"<{name}>"
        for table in (self.chars, self.function_keys):
            for name, code in table.items():
                if code == keycode:
                    return name
        return None

    def modifier_rank(self, part: str) -> int | None:
        """Where a modifier part sorts in a written chord, or None for a key.
        `<ctrl>`, `<lctrl>` and `<rctrl>` share a slot."""
        for rank, name in enumerate(self.sides):
            if part in (f"<{name}>", f"<l{name}>", f"<r{name}>"):
                return rank
        return None


@dataclass(frozen=True)
class Capabilities:
    """Platform *facts* (spec §1.3). If a surface needs a platform fact not
    listed here, it goes in this table, not in an `if sys.platform` branch.
    Facts decide what renders; live answers (a grant's presence, the running
    apps) come from the adapters the fact switched on."""

    keycode_table: KeycodeTable
    default_injection_strategy: InjectionStrategy
    injection_rungs: tuple[InjectionRung, ...]
    paste_chord: str
    default_overrides: tuple[AppOverride, ...]
    default_override_reasons: Mapping[str, str]
    auto_learn_overrides: bool
    stt_runtimes: Mapping[str, tuple[str, ...]]
    gpu_only_engines: frozenset[str]
    show_runtime_combo: bool
    gpu_pack_available: bool
    permission: PermissionPreflight | None
    autostart_label: str
    app_identity_placeholder: str
    app_picker: bool
    mic_permission_hint: str | None
    tray_click_toggles_pause: bool
    modifier_captions: Mapping[str, str]
    tray_icon_painted_by_os: bool
    theme_subtitle: str
    high_contrast_reason: str
    overlay: Literal["windowed"] | None
    per_app_overrides: bool
    support_tier: Tier | None
    support_tier_summary: str | None
    default_combo: str
    default_cleanup_combo: str
    chords_need_key: bool = False
    hotkey_available: bool = True
    hotkey_note: str | None = None
    paste_note: str | None = None
    desktop_file_name: str | None = None
    gpu_pack_editions: Mapping[str, str] = field(default_factory=dict)
    recommend_parakeet_on_cpu: bool = False


class KeyboardOutput(Protocol):
    """Synthetic keyboard primitives; the injection ladder stays in inject.py."""

    def send_text_units(self, units: list[int]) -> bool:
        """Type UTF-16 code units. False on a detectable short send."""
        ...

    def send_chord(self, keys: list[int]) -> None:
        """Press and release keycodes as one chord (the paste chord)."""
        ...

    def send_mask_key(self) -> None:
        """The Start-menu MenuMaskKey trick; a no-op where menus don't pop."""
        ...

    def modifiers_down(self) -> bool:
        """Is any modifier key physically held right now?"""
        ...


class Clipboard(Protocol):
    def get_text(self) -> str | None: ...

    def set_text(self, text: str, exclude_from_history: bool) -> None: ...

    def sequence_number(self) -> int:
        """A counter that moves whenever anyone writes the clipboard — the
        guard for restoring only what nobody else touched."""
        ...


class FocusedApp(Protocol):
    def name(self) -> str:
        """The focused app's identity — executable name on Windows, bundle id
        on macOS — or the shared "unknown" sentinel."""
        ...

    def window_rect(self) -> tuple[int, int, int, int] | None:
        """(left, top, right, bottom) of the focused window, or None."""
        ...

    def injection_blocked(self) -> str | None:
        """A human-readable reason synthetic input cannot land (elevated
        window under UIPI, secure event input), or None when clear."""
        ...

    def permission_granted(self) -> bool:
        """Is `Capabilities.permission`'s grant present? True where
        there is no preflight, and on a *failed* probe — a broken check must
        nag nobody."""
        ...

    def running_apps(self) -> list[tuple[str, str]]:
        """(display name, identity) of the running apps a user could target —
        regular-activation-policy apps on macOS (§5.2). Empty where the
        overrides pane lists process names instead (`app_picker` False)."""
        ...

    def display_name(self, identity: str) -> str | None:
        """The human name behind a stored identity, resolved against what is
        running right now, or None — rows render the raw identity then."""
        ...


class HotkeyTap(Protocol):
    """The OS event hook. Feeds raw key events; chord.py stays pure."""

    def start(self, on_event: Callable[[int, bool, bool], None],
              chords: tuple[str, ...] = ()) -> None:
        """Begin listening; on_event(keycode, is_down, injected) is called on
        the hook's own thread and must stay fast. `chords` are the combos a
        shortcut-binding platform must register; a global hook ignores them."""
        ...

    def stop(self) -> None: ...

    def bindings(self) -> dict[str, str]:
        """Where the desktop owns the shortcut: shortcut id ("dictate",
        "cleanup") → the binding it reports, in its own words. Empty where
        Cadent's hook is authoritative."""
        ...


class HardwareProbe(Protocol):
    def cuda_total_memory(self) -> float | None: ...

    def dx12_gpu_present(self) -> bool: ...

    def processor_name(self) -> str: ...

    def nvidia_driver_present(self) -> bool: ...

    def cuda_driver_version(self) -> int | None:
        """The CUDA version the installed driver supports, as
        `cuDriverGetVersion` reports it (13000 for CUDA 13.0 — an R580
        driver), or None where there is no driver or it cannot be read."""
        ...

    def metal_gpu_present(self) -> bool:
        """A Metal GPU the llama.cpp build can offload to — true on every
        Apple Silicon Mac, false everywhere else (#146)."""
        ...


class Autostart(Protocol):
    def run_command(self) -> str: ...

    def set_enabled(self, enabled: bool) -> None: ...

    def is_enabled(self) -> bool: ...



class SingleInstance(Protocol):
    def acquire(self) -> bool:
        """True when we are the only Cadent running. The claim must die
        with the process — no stale state to clean up."""
        ...

    def serve_second_launch(self, on_launch: Callable[[], None]) -> None:
        """Call `on_launch` (on a thread of the adapter's own — callers
        marshal) whenever a second Cadent starts and finds this one. A no-op
        where a second launch has nothing to say."""
        ...


class DesktopEnv(Protocol):
    def register_identity(self) -> None:
        """Make the desktop know this app by its id (Linux: the launcher
        entry, icons and the Wayland app_id); a no-op elsewhere. Called once
        the Qt application exists; never raises."""
        ...

    def open_path(self, path: Path) -> None:
        """Open a file in the user's associated app; never blocks, never raises."""
        ...

    def request_permission(self) -> None:
        """Start the flow that asks for `Capabilities.permission`'s grant
        (a deep link to System Settings ▸ Accessibility on darwin); a no-op
        where there is none. Fire-and-forget: never blocks, never raises."""
        ...

    def keep_full_speed(self) -> None:
        """Ask the OS not to slow this process down for having no window
        (Windows' EcoQoS, which parks it on the efficiency cores); a no-op
        elsewhere. Never raises."""
        ...

    def text_scale_factor(self) -> float: ...

    def high_contrast(self) -> bool: ...

    def animations_enabled(self) -> bool: ...

    def tray_ink(self) -> str:
        """The colour the tray mark must be painted to read against this OS's
        tray surface, as "#rrggbb".

        Deliberately *not* the app's colour mode. The tray sits on the
        taskbar, which Windows themes with its own setting, and Cadent's own
        Light/Dark preference must never reach it — a user could otherwise
        make their own tray icon invisible by picking a theme. Never called
        where `Capabilities.tray_icon_painted_by_os` is true."""
        ...

    def watch_tray_ink(self, on_change: Callable[[], None]) -> None:
        """Begin watching for changes to what `tray_ink()` would return.

        Like `HotkeyTap.start`, `on_change` arrives on the watcher's own
        thread and must stay fast — the tray lives on the GUI thread, so
        callers marshal. A no-op where the OS paints the mark."""
        ...

    def stop_watching_tray_ink(self) -> None: ...


@dataclass(frozen=True)
class Platform:
    """One OS, assembled: the eight adapters plus the fact table."""

    capabilities: Capabilities
    keyboard: KeyboardOutput
    clipboard: Clipboard
    focused_app: FocusedApp
    hotkey_tap: HotkeyTap
    hardware: HardwareProbe
    autostart: Autostart
    single_instance: SingleInstance
    desktop: DesktopEnv
