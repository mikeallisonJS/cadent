"""Keycode tables as pure data, importable on any OS.

The table for an OS is that OS's fact, but a dict of ints has no OS imports —
keeping the tables here (rather than inside the per-OS adapter modules the
factory alone may import) is what lets either OS's chord logic test anywhere,
which spec §1.2 asks for by name.
"""

from __future__ import annotations

from .base import KeycodeTable


def _sided(sides: dict[str, tuple[int, int]]) -> dict[str, frozenset[int]]:
    groups: dict[str, frozenset[int]] = {}
    for name, (left, right) in sides.items():
        for side, code in (("l", left), ("r", right)):
            groups[f"<{side}{name}>"] = frozenset({code})
            groups[f"<{name}_{side}>"] = frozenset({code})
    return groups


VK_SHIFT = 0x10
VK_CONTROL = 0x11
VK_ALT = 0x12
VK_LSHIFT = 0xA0
VK_RSHIFT = 0xA1
VK_LCONTROL = 0xA2
VK_RCONTROL = 0xA3
VK_LALT = 0xA4
VK_RALT = 0xA5
VK_LWIN = 0x5B
VK_RWIN = 0x5C
VK_F1 = 0x70

_VK_SIDES: dict[str, tuple[int, int]] = {
    "ctrl": (VK_LCONTROL, VK_RCONTROL),
    "shift": (VK_LSHIFT, VK_RSHIFT),
    "alt": (VK_LALT, VK_RALT),
    "cmd": (VK_LWIN, VK_RWIN),
}

_VK_GROUPS: dict[str, frozenset[int]] = {
    "<ctrl>": frozenset({VK_CONTROL, VK_LCONTROL, VK_RCONTROL}),
    "<shift>": frozenset({VK_SHIFT, VK_LSHIFT, VK_RSHIFT}),
    "<alt>": frozenset({VK_ALT, VK_LALT, VK_RALT}),
    "<cmd>": frozenset({VK_LWIN, VK_RWIN}),
    **_sided(_VK_SIDES),
}

_VK_MODIFIERS: dict[str, int] = {
    "ctrl": VK_CONTROL, "shift": VK_SHIFT, "alt": VK_ALT, "win": VK_LWIN,
}

WIN32_KEYCODES = KeycodeTable(
    groups=_VK_GROUPS,
    modifiers=_VK_MODIFIERS,
    chars={c: ord(c.upper()) for c in "abcdefghijklmnopqrstuvwxyz0123456789"},
    function_keys={f"f{n}": VK_F1 + n - 1 for n in range(1, 25)},
    ord_fallback=True,
    sides=_VK_SIDES,
)

_CARBON_CHARS: dict[str, int] = {
    "a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7,
    "c": 8, "v": 9, "b": 11, "q": 12, "w": 13, "e": 14, "r": 15, "y": 16,
    "t": 17, "1": 18, "2": 19, "3": 20, "4": 21, "5": 22, "6": 23, "9": 25,
    "7": 26, "8": 28, "0": 29, "o": 31, "u": 32, "i": 34, "p": 35, "l": 37,
    "j": 38, "k": 40, "n": 45, "m": 46,
}

_CARBON_MODIFIERS: dict[str, int] = {
    "cmd": 55, "win": 55, "shift": 56, "alt": 58, "option": 58, "ctrl": 59,
}

_CARBON_FUNCTION_KEYS: dict[str, int] = {
    "f1": 122, "f2": 120, "f3": 99, "f4": 118, "f5": 96, "f6": 97, "f7": 98,
    "f8": 100, "f9": 101, "f10": 109, "f11": 103, "f12": 111, "f13": 105,
    "f14": 107, "f15": 113, "f16": 106, "f17": 64, "f18": 79, "f19": 80,
    "f20": 90,
}

_CARBON_GROUPS: dict[str, frozenset[int]] = {
    "<ctrl>": frozenset({59, 62}),
    "<shift>": frozenset({56, 60}),
    "<alt>": frozenset({58, 61}),
    "<cmd>": frozenset({55, 54}),
    **_sided(_CARBON_SIDES := {"ctrl": (59, 62), "shift": (56, 60),
                               "alt": (58, 61), "cmd": (55, 54)}),
}

DARWIN_KEYCODES = KeycodeTable(
    groups=_CARBON_GROUPS,
    modifiers=_CARBON_MODIFIERS,
    chars=_CARBON_CHARS,
    function_keys=_CARBON_FUNCTION_KEYS,
    ord_fallback=False,
    sides=_CARBON_SIDES,
)


XK_F1 = 0xFFBE
XK_Shift_L = 0xFFE1
XK_Shift_R = 0xFFE2
XK_Control_L = 0xFFE3
XK_Control_R = 0xFFE4
XK_Alt_L = 0xFFE9
XK_Alt_R = 0xFFEA
XK_Super_L = 0xFFEB
XK_Super_R = 0xFFEC

_KEYSYM_SIDES: dict[str, tuple[int, int]] = {
    "ctrl": (XK_Control_L, XK_Control_R),
    "shift": (XK_Shift_L, XK_Shift_R),
    "alt": (XK_Alt_L, XK_Alt_R),
    "cmd": (XK_Super_L, XK_Super_R),
}

_KEYSYM_GROUPS: dict[str, frozenset[int]] = {
    f"<{name}>": frozenset(pair) for name, pair in _KEYSYM_SIDES.items()
}
_KEYSYM_GROUPS.update(_sided(_KEYSYM_SIDES))

LINUX_KEYCODES = KeycodeTable(
    groups=_KEYSYM_GROUPS,
    modifiers={"ctrl": XK_Control_L, "shift": XK_Shift_L, "alt": XK_Alt_L,
               "option": XK_Alt_L, "cmd": XK_Super_L, "win": XK_Super_L,
               "super": XK_Super_L},
    chars={**{c: ord(c) for c in "abcdefghijklmnopqrstuvwxyz0123456789"},
           "space": 0x20},
    function_keys={f"f{n}": XK_F1 + n - 1 for n in range(1, 25)},
    ord_fallback=False,
    sides=_KEYSYM_SIDES,
)
