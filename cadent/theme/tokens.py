"""The design tokens (spec §1.4), and the contrast audit that keeps them honest.

Three parts: theme-independent BASE, plus DARK and LIGHT colour columns with
**identical key names** — that constraint is what makes swapping a column at
runtime safe, and `test_theme_tokens.py` asserts it.

Deliberately Qt-free: the audit is a pure function over hex strings so it can
run as a unit test rather than as a prototype script someone remembers to run.
"""

from __future__ import annotations

from typing import NamedTuple

BASE: dict[str, object] = {
    "font_family": '"Segoe UI", "Helvetica Neue"',
    "fs_display": 22,
    "fs_title": 18,
    "fs_row": 10.5,
    "fs_body": 10,
    "fs_desc": 9,
    "fs_caps": 8.5,
    "fw_regular": 400,
    "fw_medium": 600,
    "fw_bold": 700,
    "tracking_caps": 2.0,
    "sp_1": 4,
    "sp_2": 8,
    "sp_3": 12,
    "sp_4": 18,
    "sp_5": 28,
    "sp_6": 36,
    "r_field": 9,
    "r_nav": 9,
    "r_row": 12,
    "r_table_inner": 11,
    "r_card": 14,
    "r_btn": 17,
    "progress_h": 8,
    "progress_r": 5,
    "progress_chunk_r": 4,
    "toggle_w": 38,
    "toggle_h": 20,
    "toggle_knob": 14,
    "radio_outer": 16,
    "radio_ring": 5,
    "combo_arrow_w": 26,
    "chevron_w": 12,
    "chevron_h": 8,
    "spin_arrow_w": 8,
    "spin_arrow_h": 5,
    "row_pad_h": 18,
    "row_pad_v": 12,
    "sidebar_min_w": 220,
    "focus_w": 2,
    "focus_offset": 2,
    "pill_h": 40,
    "pill_r": 20,
    "pill_min_w": 132,
    "pill_max_w": 280,
    "pill_margin_bottom": 80,
    "pill_shadow_margin": 28,
    "pill_pad_h": 14,
    "pill_glyph": 18,
    "pill_gap": 10,
    "meter_bars": 14,
    "meter_bar_w": 3,
    "meter_gap": 3,
    "meter_bar_r": 1.5,
    "meter_floor_h": 3,
    "meter_span": 22,
    "meter_decay_ms": 200,
    "meter_silence_ms": 2000,
    "fps": 30,
    "fade_in_ms": 100,
    "fade_out_ms": 180,
    "width_tween_ms": 150,
    "min_visible_ms": 400,
    "transient_ms": 1000,
    "paused_ms": 1500,
    "brand": "#7a5cff",
}

DARK: dict[str, str] = {
    "bg": "#14111a",
    "bg_sidebar": "#191521",
    "sidebar_border": "#241e30",
    "surface": "#1c1726",
    "surface_hover": "#221c2e",
    "input_bg": "#221c2e",
    "field_border": "#322a44",
    "selected": "#2a2140",
    "border": "#302943",
    "border_strong": "#3a3350",
    "text": "#edeaf6",
    "text_dim": "#a79fc0",
    "text_faint": "#8b83a6",
    "accent_fill_a": "#9678ff",
    "accent_fill_b": "#7a5cff",
    "accent_fill_hover_a": "#a488ff",
    "accent_fill_hover_b": "#8a6eff",
    "accent_text": "#9678ff",
    "accent_soft_bg": "#221a38",
    "accent_soft_border": "#9678ff",
    "on_accent": "#ffffff",
    "danger": "#ff6b6b",
    "warning": "#f0a94c",
    "success": "#4fd18b",
    "warning_soft_bg": "#33240f",
    "scrollbar": "#322a44",
    "focus_ring": "#9678ff",
    "focus_ring_on_accent": "#fcfbff",
    "hud_surface": "#15121c",
    "hud_alpha": "248",
    "hud_border": "rgba(255,255,255,0.14)",
    "hud_text": "#f3f0fa",
    "hud_text_dim": "#b6adce",
    "hud_shadow": "rgba(0,0,0,0.59)",
    "hud_shadow_blur": "26",
    "hud_shadow_dy": "8",
    "hud_danger": "#ff7a7a",
    "hud_muted": "#8d84a6",
    "hud_meter_a": "#9678ff",
    "hud_meter_b": "#7a5cff",
    "hud_meter_silent": "#56506b",
}

LIGHT: dict[str, str] = {
    "bg": "#f1eff7",
    "bg_sidebar": "#f7f6fb",
    "sidebar_border": "#e4e0ee",
    "surface": "#ffffff",
    "surface_hover": "#f4f2f9",
    "input_bg": "#f5f3fa",
    "field_border": "#d8d3e6",
    "selected": "#ebe4fe",
    "border": "#e6e2f0",
    "border_strong": "#c9c2dc",
    "text": "#1b1826",
    "text_dim": "#57506e",
    "text_faint": "#6d6685",
    "accent_fill_a": "#9678ff",
    "accent_fill_b": "#7a5cff",
    "accent_fill_hover_a": "#8a6bf5",
    "accent_fill_hover_b": "#6d4df5",
    "accent_text": "#6f47e0",
    "accent_soft_bg": "#f4efff",
    "accent_soft_border": "#9678ff",
    "on_accent": "#ffffff",
    "danger": "#c62f2f",
    "warning": "#9a5c07",
    "success": "#12754a",
    "warning_soft_bg": "#fdf0d5",
    "scrollbar": "#d8d3e6",
    "focus_ring": "#6f47e0",
    "focus_ring_on_accent": "#fcfbff",
    "hud_surface": "#262130",
    "hud_alpha": "250",
    "hud_border": "rgba(255,255,255,0.14)",
    "hud_text": "#f6f4fb",
    "hud_text_dim": "#c2bad6",
    "hud_shadow": "rgba(31,26,45,0.35)",
    "hud_shadow_blur": "30",
    "hud_shadow_dy": "10",
    "hud_danger": "#ff8a8a",
    "hud_muted": "#9a92b2",
    "hud_meter_a": "#a88fff",
    "hud_meter_b": "#8b6dff",
    "hud_meter_silent": "#6b6484",
}


def tokens(theme: str) -> dict:
    """The full token dict for a theme.

    Written `light → LIGHT, else → DARK` on purpose: Qt reports
    `ColorScheme.Unknown` under a Windows contrast theme, and the naive
    `dark → DARK, else → LIGHT` form silently serves *light* tokens under a
    dark contrast theme. This form lands the overloaded Unknown on dark — the
    design's home column (spec §1.3).
    """
    return {**BASE, **(LIGHT if theme == "light" else DARK)}


TASKBAR_DARK = "#1f1f1f"
TASKBAR_LIGHT = "#f3f3f3"


def _lin(channel: float) -> float:
    return channel / 12.92 if channel <= 0.04045 else ((channel + 0.055) / 1.055) ** 2.4


def luminance(hex_color: str) -> float:
    """WCAG relative luminance of a `#rrggbb` string."""
    raw = hex_color.lstrip("#")
    r, g, b = (int(raw[i:i + 2], 16) / 255 for i in (0, 2, 4))
    return 0.2126 * _lin(r) + 0.7152 * _lin(g) + 0.0722 * _lin(b)


def contrast(fg: str, bg: str) -> float:
    """WCAG contrast ratio between two `#rrggbb` strings."""
    a, b = luminance(fg), luminance(bg)
    hi, lo = max(a, b), min(a, b)
    return (hi + 0.05) / (lo + 0.05)


class AuditPair(NamedTuple):
    fg: str
    bg: str
    min_ratio: float


AUDIT_PAIRS: tuple[AuditPair, ...] = (
    AuditPair("text", "surface", 4.5),
    AuditPair("text", "bg", 4.5),
    AuditPair("text_dim", "surface", 4.5),
    AuditPair("text_faint", "surface", 3.0),
    AuditPair("text_faint", "input_bg", 4.5),
    AuditPair("accent_text", "surface", 4.5),
    AuditPair("accent_text", "bg", 4.5),
    AuditPair("on_accent", "accent_fill_a", 3.0),
    AuditPair("on_accent", "accent_fill_b", 3.0),
    AuditPair("danger", "surface", 4.5),
    AuditPair("warning", "surface", 4.5),
    AuditPair("accent_text", "accent_soft_bg", 4.5),
    AuditPair("warning", "warning_soft_bg", 4.5),
    AuditPair("success", "surface", 4.5),
    AuditPair("border", "surface", 1.2),
    AuditPair("hud_text", "hud_surface", 4.5),
    AuditPair("hud_text_dim", "hud_surface", 4.5),
    AuditPair("hud_danger", "hud_surface", 4.5),
    AuditPair("hud_muted", "hud_surface", 3.0),
    AuditPair("hud_meter_a", "hud_surface", 3.0),
)

FOCUS_SURFACES: tuple[str, ...] = (
    "bg", "bg_sidebar", "surface", "surface_hover", "input_bg", "selected",
    "accent_soft_bg",
)
FOCUS_ON_ACCENT_SURFACES: tuple[str, ...] = ("accent_fill_a", "accent_fill_b")

TASKBAR_MARKS: tuple[str, ...] = ("brand",)


def audit(theme: str) -> list[tuple[str, str, float, float]]:
    """(fg, bg, ratio, required) for every audited pair in one theme."""
    t = tokens(theme)
    rows = [(fg, bg, contrast(t[fg], t[bg]), want) for fg, bg, want in AUDIT_PAIRS]
    rows += [("focus_ring", bg, contrast(t["focus_ring"], t[bg]), 3.0)
             for bg in FOCUS_SURFACES]
    rows += [("focus_ring_on_accent", bg,
              contrast(t["focus_ring_on_accent"], t[bg]), 3.0)
             for bg in FOCUS_ON_ACCENT_SURFACES]
    return rows


def taskbar_audit() -> list[tuple[str, float, float]]:
    """(token, ratio on a dark taskbar, ratio on a light taskbar)."""
    return [(name, contrast(BASE[name], TASKBAR_DARK),
             contrast(BASE[name], TASKBAR_LIGHT))
            for name in TASKBAR_MARKS]


def print_audit() -> None:
    """Human-readable audit, for `python -m cadent.theme.tokens`."""
    for theme in ("dark", "light"):
        print(f"\n  {theme.upper()}")
        for fg, bg, ratio, want in audit(theme):
            flag = "ok  " if ratio >= want else "FAIL"
            print(f"    {flag} {fg:>20} on {bg:<16} {ratio:5.2f}  (want {want})")
    print("\n  TASKBAR (theme-agnostic, both polarities)")
    for name, dark, light in taskbar_audit():
        flag = "ok  " if min(dark, light) >= 3.0 else "FAIL"
        print(f"    {flag} {name:<16} {BASE[name]}  dark {dark:4.2f}  "
              f"light {light:4.2f}   L={luminance(str(BASE[name])):.3f}")


if __name__ == "__main__":  # pragma: no cover
    print_audit()
