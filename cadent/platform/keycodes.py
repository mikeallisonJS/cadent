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


_VK_GROUPS: dict[str, frozenset[int]] = {
    "<ctrl>": frozenset({0x11, 0xA2, 0xA3}),
    "<shift>": frozenset({0x10, 0xA0, 0xA1}),
    "<alt>": frozenset({0x12, 0xA4, 0xA5}),
    "<cmd>": frozenset({0x5B, 0x5C}),
    **_sided(_VK_SIDES := {"ctrl": (0xA2, 0xA3), "shift": (0xA0, 0xA1),
                           "alt": (0xA4, 0xA5), "cmd": (0x5B, 0x5C)}),
}

_VK_MODIFIERS: dict[str, int] = {"ctrl": 0x11, "shift": 0x10, "alt": 0x12, "win": 0x5B}

WIN32_KEYCODES = KeycodeTable(
    groups=_VK_GROUPS,
    modifiers=_VK_MODIFIERS,
    chars={c: ord(c.upper()) for c in "abcdefghijklmnopqrstuvwxyz0123456789"},
    function_keys={f"f{n}": 0x70 + n - 1 for n in range(1, 25)},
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


_KEYSYM_SIDES: dict[str, tuple[int, int]] = {
    "ctrl": (0xFFE3, 0xFFE4),
    "shift": (0xFFE1, 0xFFE2),
    "alt": (0xFFE9, 0xFFEA),
    "cmd": (0xFFEB, 0xFFEC),
}

_KEYSYM_GROUPS: dict[str, frozenset[int]] = {
    f"<{name}>": frozenset(pair) for name, pair in _KEYSYM_SIDES.items()
}
_KEYSYM_GROUPS.update(_sided(_KEYSYM_SIDES))

LINUX_KEYCODES = KeycodeTable(
    groups=_KEYSYM_GROUPS,
    modifiers={"ctrl": 0xFFE3, "shift": 0xFFE1, "alt": 0xFFE9, "option": 0xFFE9,
               "cmd": 0xFFEB, "win": 0xFFEB, "super": 0xFFEB},
    chars={**{c: ord(c) for c in "abcdefghijklmnopqrstuvwxyz0123456789"},
           "space": 0x20},
    function_keys={f"f{n}": 0xFFBD + n for n in range(1, 25)},
    ord_fallback=False,
    sides=_KEYSYM_SIDES,
)
