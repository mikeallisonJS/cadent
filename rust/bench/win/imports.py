"""List what a Windows executable asks the loader for, and when.

usage: imports.py <file.exe> [...]

Prints the libraries in the import table, which must all be present for the
program to start, and those in the delay-load table, which are looked for
only when first used.
"""

from __future__ import annotations

import struct
import sys
from pathlib import Path


def tables(data: bytes) -> tuple[list[str], list[str]]:
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    sections = struct.unpack_from("<H", data, pe + 6)[0]
    optional = pe + 24
    size = struct.unpack_from("<H", data, pe + 20)[0]
    directories = optional + (112 if struct.unpack_from("<H", data, optional)[0] == 0x20B else 96)
    layout = [
        struct.unpack_from("<IIII", data, optional + size + 40 * index + 8)
        for index in range(sections)
    ]

    def offset(rva: int) -> int:
        for virtual_size, virtual_address, raw_size, raw_offset in layout:
            if virtual_address <= rva < virtual_address + max(virtual_size, raw_size):
                return rva - virtual_address + raw_offset
        raise ValueError(f"address {rva:#x} is in no section")

    def name_at(rva: int) -> str:
        start = offset(rva)
        return data[start : data.index(b"\0", start)].decode("ascii")

    def names(directory: int, entry: int, field: int) -> list[str]:
        rva = struct.unpack_from("<I", data, directories + 8 * directory)[0]
        found = []
        position = offset(rva) if rva else None
        while position is not None:
            name = struct.unpack_from("<I", data, position + field)[0]
            if not name:
                break
            found.append(name_at(name))
            position += entry
        return sorted(found, key=str.lower)

    return names(1, 20, 12), names(13, 32, 4)


def main() -> int:
    for argument in sys.argv[1:]:
        at_start, on_use = tables(Path(argument).read_bytes())
        print(Path(argument).name)
        print("  needed to start:", ", ".join(at_start))
        print("  loaded on first use:", ", ".join(on_use) or "none")
    return 0


if __name__ == "__main__":
    sys.exit(main())
