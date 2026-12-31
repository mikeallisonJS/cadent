"""Collect the licence texts of every crate linked into the Windows build.

usage: crate_licenses.py <rust dir> <output dir>

Walks `cargo metadata` from the two packages through their normal
dependencies for Windows, leaving out what only builds or tests them, and
copies each crate's own licence files out of its source. Writes an index of
every crate with its licence expression, and says which shipped no text.
"""

from __future__ import annotations

import json
import shutil
import subprocess
import sys
from pathlib import Path

TARGET = "x86_64-pc-windows-msvc"
ROOTS = ("cadent", "cadent-settings")
NAMES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")


def linked(metadata: dict) -> list[dict]:
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    pending = [package["id"] for package in metadata["packages"] if package["name"] in ROOTS]
    seen: set[str] = set()
    while pending:
        current = pending.pop()
        if current in seen:
            continue
        seen.add(current)
        for dependency in nodes[current]["deps"]:
            if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                pending.append(dependency["pkg"])
    return sorted(
        (packages[i] for i in seen if packages[i]["name"] not in ROOTS),
        key=lambda package: (package["name"], package["version"]),
    )


def main() -> int:
    rust, out = Path(sys.argv[1]), Path(sys.argv[2])
    metadata = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET],
            cwd=rust,
            check=True,
            capture_output=True,
            encoding="utf-8",
        ).stdout
    )
    out.mkdir(parents=True, exist_ok=True)
    index, without = [], []
    for package in linked(metadata):
        label = f"{package['name']}-{package['version']}"
        source = Path(package["manifest_path"]).parent
        texts = [
            path
            for path in sorted(source.iterdir())
            if path.is_file() and path.name.upper().startswith(NAMES)
        ]
        license_dir = source / "LICENSES"
        if license_dir.is_dir():
            texts += sorted(path for path in license_dir.iterdir() if path.is_file())
        for text in texts:
            target = out / label / text.name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(text, target)
        if not texts:
            without.append(label)
        index.append(f"{label}\t{package.get('license') or package.get('license_file') or 'unstated'}")
    (out / "CRATES.txt").write_text(
        "Rust crates linked into Cadent, with the licence each states.\n"
        "The text of each is in the folder of its name, where the crate ships one.\n\n"
        + "\n".join(index)
        + "\n",
        encoding="utf-8",
    )
    print(f"{len(index)} crates, {len(without)} with no licence file of their own")
    for label in without:
        print(f"  no text: {label}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
