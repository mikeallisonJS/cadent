"""The portable win32 column, shared by `win32` and `fallback`."""

from __future__ import annotations

from .. import config
from .base import DEFAULT_CLEANUP_COMBO, DEFAULT_COMBO, Capabilities
from .keycodes import WIN32_KEYCODES

PORTABLE_CAPABILITIES = Capabilities(
    keycode_table=WIN32_KEYCODES,
    default_injection_strategy="type",
    injection_rungs=("type", "paste"),
    paste_chord="ctrl+v",
    default_overrides=tuple(config._default_overrides()),
    default_override_reasons=config.DEFAULT_OVERRIDE_REASONS,
    auto_learn_overrides=True,
    stt_runtimes=config.STT_RUNTIMES,
    gpu_only_engines=frozenset({"parakeet"}),
    show_runtime_combo=True,
    gpu_pack_available=True,
    gpu_pack_editions={"faster-whisper": "cublas-win"},
    permission=None,
    autostart_label="Start with Windows",
    app_identity_placeholder="app.exe",
    app_picker=False,
    mic_permission_hint=None,
    tray_click_toggles_pause=True,
    modifier_captions={"ctrl": "Ctrl", "shift": "Shift", "alt": "Alt",
                       "option": "Alt", "win": "Win", "cmd": "Win"},
    tray_icon_painted_by_os=False,
    theme_subtitle="Follows your system colour mode",
    high_contrast_reason=("Your system is using a contrast theme, so Cadent "
                          "is following its colours"),
    overlay="windowed",
    per_app_overrides=True,
    support_tier=None,
    support_tier_summary=None,
    default_combo=DEFAULT_COMBO,
    default_cleanup_combo=DEFAULT_CLEANUP_COMBO,
)
