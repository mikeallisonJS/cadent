"""Wrap dist/Cadent.app in a drag-to-Applications disk image (#171).

Usage: python scripts/build_dmg.py [--version X.Y.Z]

The macOS counterpart of packaging/cadent.iss: where Windows gets a per-user
Inno installer, a Mac gets the convention it already knows — a disk image
holding the app and a symlink to /Applications, dragged across by hand. No
admin prompt either way, and nothing to uninstall but the bundle.

Requires: dist/Cadent.app from scripts/build.py, and macOS (hdiutil, ditto).
Signing is the workflow's job — this only packages what it is given.
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
APP = REPO / "dist" / "Cadent.app"
STAGE = REPO / "build" / "dmg"
OUT_DIR = REPO / "dist" / "installer"

ARCH = "arm64"
DMG_FORMAT = "UDZO"
DMG_FS = "HFS+"


def run(cmd: list[str]) -> None:
    print(f"+ {' '.join(cmd)}", flush=True)
    subprocess.run(cmd, check=True)


def copy_preserving_signature(app: Path, dest: Path) -> None:
    run(["ditto", str(app), str(dest)])


def stamp_volume_icon(stage: Path, icns: Path) -> None:
    if not icns.exists():
        return
    shutil.copy2(icns, stage / ".VolumeIcon.icns")
    if shutil.which("SetFile"):
        run(["SetFile", "-a", "C", str(stage)])
    else:
        print("note: SetFile not found — the volume ships without its "
              "custom icon", flush=True)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--version", default=os.environ.get("CADENT_VERSION", "0.0.0"),
                        help="version for the filename (default: $CADENT_VERSION)")
    args = parser.parse_args()

    if sys.platform != "darwin":
        print("build_dmg.py needs macOS — hdiutil and ditto are the tools "
              "that make a correct image", file=sys.stderr)
        return 1
    if not APP.exists():
        print(f"{APP} not found — run scripts/build.py first", file=sys.stderr)
        return 1

    if STAGE.exists():
        shutil.rmtree(STAGE)
    STAGE.mkdir(parents=True)
    copy_preserving_signature(APP, STAGE / "Cadent.app")
    os.symlink("/Applications", STAGE / "Applications")
    stamp_volume_icon(STAGE, REPO / "packaging" / "icons" / "cadent.icns")

    OUT_DIR.mkdir(parents=True, exist_ok=True)
    dmg = OUT_DIR / f"Cadent-{args.version}-{ARCH}.dmg"
    dmg.unlink(missing_ok=True)
    run(["hdiutil", "create", "-volname", "Cadent", "-srcfolder", str(STAGE),
         "-ov", "-format", DMG_FORMAT, "-fs", DMG_FS, str(dmg)])

    print(f"OK: {dmg} ({dmg.stat().st_size / 1_000_000:.0f} MB)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
