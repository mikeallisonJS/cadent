"""A stand-in for a wlroots compositor's virtual keyboard, for a machine that has none.

    python fake_wlroots.py SOCKET LOG

Listens on SOCKET as a Wayland compositor that offers `wl_seat` and
`zwp_virtual_keyboard_manager_v1` and nothing else. It draws nothing and has no windows. What
a client's virtual keyboard sends is decoded as wlroots decodes it: the keymap the client
uploads is compiled by libxkbcommon from the mapped file, and each key is looked up in it.
LOG gets one line for every keymap, key and modifier state, and what the presses spell.
"""

import ctypes
import mmap
import os
import selectors
import socket
import struct
import sys

xkb = ctypes.CDLL("libxkbcommon.so.0")
xkb.xkb_context_new.restype = ctypes.c_void_p
xkb.xkb_keymap_new_from_string.restype = ctypes.c_void_p
xkb.xkb_keymap_new_from_string.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int, ctypes.c_int]
xkb.xkb_state_new.restype = ctypes.c_void_p
xkb.xkb_state_new.argtypes = [ctypes.c_void_p]
xkb.xkb_state_key_get_utf8.argtypes = [ctypes.c_void_p, ctypes.c_uint32, ctypes.c_char_p, ctypes.c_size_t]
xkb.xkb_state_key_get_one_sym.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
xkb.xkb_state_key_get_one_sym.restype = ctypes.c_uint32
xkb.xkb_keysym_get_name.argtypes = [ctypes.c_uint32, ctypes.c_char_p, ctypes.c_size_t]
xkb.xkb_state_update_mask.argtypes = [ctypes.c_void_p] + [ctypes.c_uint32] * 6
xkb.xkb_state_mod_name_is_active.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
CONTEXT = xkb.xkb_context_new(0)
GLOBALS = [(1, "wl_seat", 1), (2, "zwp_virtual_keyboard_manager_v1", 1)]
LOG = sys.argv[2]
typed = []


def note(line):
    with open(LOG, "a", encoding="utf-8") as out:
        out.write(line + "\n")


def text(value):
    raw = value.encode() + b"\0"
    return struct.pack("<I", len(raw)) + raw + b"\0" * (-len(raw) % 4)


class Client:
    def __init__(self, conn):
        self.conn, self.buffer, self.fds = conn, b"", []
        self.objects = {1: "wl_display"}
        self.state = None

    def event(self, target, opcode, body=b""):
        self.conn.sendall(struct.pack("<II", target, (8 + len(body)) << 16 | opcode) + body)

    def read(self):
        data, ancillary, _, _ = self.conn.recvmsg(65536, socket.CMSG_SPACE(4 * 16))
        for level, kind, payload in ancillary:
            if level == socket.SOL_SOCKET and kind == socket.SCM_RIGHTS:
                self.fds += list(struct.unpack(f"{len(payload) // 4}i", payload))
        if not data:
            return False
        self.buffer += data
        while len(self.buffer) >= 8:
            target, word = struct.unpack_from("<II", self.buffer)
            size, opcode = word >> 16, word & 0xFFFF
            if len(self.buffer) < size:
                break
            self.request(target, opcode, self.buffer[8:size])
            self.buffer = self.buffer[size:]
        return True

    def request(self, target, opcode, body):
        kind = self.objects.get(target)
        if kind == "wl_display" and opcode == 0:
            (callback,) = struct.unpack("<I", body)
            self.event(callback, 0, struct.pack("<I", 0))
            self.event(1, 1, struct.pack("<I", callback))
        elif kind == "wl_display" and opcode == 1:
            (registry,) = struct.unpack("<I", body)
            self.objects[registry] = "wl_registry"
            for name, interface, version in GLOBALS:
                self.event(registry, 0, struct.pack("<I", name) + text(interface) + struct.pack("<I", version))
        elif kind == "wl_registry" and opcode == 0:
            name, length = struct.unpack_from("<II", body)
            interface = body[8:8 + length - 1].decode()
            _version, new = struct.unpack_from("<II", body, 8 + length + (-length % 4))
            self.objects[new] = interface
            if interface == "wl_seat":
                self.event(new, 0, struct.pack("<I", 2))
        elif kind == "zwp_virtual_keyboard_manager_v1" and opcode == 0:
            _seat, new = struct.unpack("<II", body)
            self.objects[new] = "zwp_virtual_keyboard_v1"
            note("a virtual keyboard was created")
        elif kind == "zwp_virtual_keyboard_v1":
            self.keyboard(opcode, body)

    def keyboard(self, opcode, body):
        if opcode == 0:
            _format, size = struct.unpack("<II", body)
            fd = self.fds.pop(0)
            mapped = mmap.mmap(fd, size, mmap.MAP_PRIVATE, mmap.PROT_READ)
            keymap = xkb.xkb_keymap_new_from_string(CONTEXT, mapped[:], 1, 0)
            os.close(fd)
            self.state = xkb.xkb_state_new(keymap) if keymap else None
            note(f"keymap of {size} bytes: {'compiled by libxkbcommon' if keymap else 'REFUSED by libxkbcommon'}")
        elif opcode == 1 and self.state:
            _time, key, pressed = struct.unpack("<III", body)
            name = ctypes.create_string_buffer(64)
            xkb.xkb_keysym_get_name(xkb.xkb_state_key_get_one_sym(self.state, key + 8), name, 64)
            spelled = ctypes.create_string_buffer(16)
            xkb.xkb_state_key_get_utf8(self.state, key + 8, spelled, 16)
            held = [mod for mod in (b"Shift", b"Control", b"Mod1", b"Mod4")
                    if xkb.xkb_state_mod_name_is_active(self.state, mod, 1) > 0]
            if pressed:
                with_mods = "+".join(mod.decode() for mod in held)
                note(f"key {key} down: {name.value.decode()}" + (f" with {with_mods}" if held else ""))
                if not held:
                    typed.append(spelled.value.decode("utf-8", "replace"))
        elif opcode == 2 and self.state:
            depressed, latched, locked, group = struct.unpack("<IIII", body)
            xkb.xkb_state_update_mask(self.state, depressed, latched, locked, 0, 0, group)
            note(f"modifiers: depressed {depressed:#x}")
        elif opcode == 3:
            note("the virtual keyboard was destroyed")


def main():
    path = sys.argv[1]
    if os.path.exists(path):
        os.unlink(path)
    server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    server.bind(path)
    server.listen(8)
    watching = selectors.DefaultSelector()
    watching.register(server, selectors.EVENT_READ, None)
    spelled_so_far = 0
    while True:
        for key, _ in watching.select(timeout=0.5):
            if key.data is None:
                conn, _ = server.accept()
                watching.register(conn, selectors.EVENT_READ, Client(conn))
                continue
            try:
                alive = key.data.read()
            except OSError:
                alive = False
            if not alive:
                watching.unregister(key.fileobj)
                key.fileobj.close()
        if len(typed) != spelled_so_far:
            spelled_so_far = len(typed)
            note("the presses so far spell: " + repr("".join(typed)))


main()
