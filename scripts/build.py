"""Build the frozen Cadent app: uv-driven PyInstaller onedir build (#47).

Usage: python scripts/build.py [--skip-sync]

Produces dist/Cadent/ on Windows and Linux and dist/Cadent.app on macOS (#171), per
packaging/cadent.spec, then verifies the load-bearing files the M3 packaging
research (#40) identified are present — a build that passes here can still
fail at runtime, so follow with scripts/smoke_frozen.py.
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from collections.abc import Iterable
from fnmatch import fnmatch
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
IS_DARWIN = sys.platform == "darwin"

DIST = REPO / "dist" / ("Cadent.app" if IS_DARWIN else "Cadent")

LOAD_BEARING = {
    "win32": [
        "Cadent.exe",
        "_internal/ctranslate2/ctranslate2.dll",
        "_internal/llama_cpp/lib/llama.dll",
        "_internal/llama_cpp/lib/ggml-vulkan.dll",
        "_internal/faster_whisper/assets/silero_vad_v6.onnx",
        "_internal/onnxruntime/capi/DirectML.dll",
        "_internal/onnx_asr/preprocessors/data/nemo128.onnx",
        "_internal/PySide6/plugins/platforms/qwindows.dll",
        "_internal/_sounddevice_data/portaudio-binaries/libportaudio64bit.dll",
    ],
    "darwin": [
        "Contents/MacOS/Cadent",
        "*/libctranslate2*.dylib",
        "*/llama_cpp/lib/libllama*.dylib",
        "*/llama_cpp/lib/libggml-metal*.dylib",
        "*/faster_whisper/assets/silero_vad_v6.onnx",
        "*/onnx_asr/preprocessors/data/nemo128.onnx",
        "*/platforms/libqcocoa.dylib",
        "*/_sounddevice_data/portaudio-binaries/libportaudio*.dylib",
    ],
    "linux": [
        "Cadent",
        "*/libctranslate2*.so*",
        "*/llama_cpp/lib/libllama.so",
        "*/llama_cpp/lib/libggml-vulkan.so",
        "*/faster_whisper/assets/silero_vad_v6.onnx",
        "*/onnx_asr/preprocessors/data/nemo128.onnx",
        "*/onnxruntime/capi/libonnxruntime_providers_cuda.so",
        "*/platforms/libqxcb.so",
        "*/platforms/libqwayland-generic.so",
        "*/wayland-shell-integration/libxdg-shell.so",
        "*/libportaudio.so*",
    ],
}

EXCLUDED_ON_PURPOSE = {
    "linux": {
        "*/libasound.so*": "alsa-lib must come from the host",
    },
}


def run(cmd: list[str]) -> None:
    print(f"+ {' '.join(cmd)}", flush=True)
    subprocess.run(cmd, cwd=REPO, check=True)


def collected(root: Path) -> dict[str, int]:
    """Every file in the build, as DIST-relative posix paths and sizes.

    os.walk with followlinks=False, not rglob: the .app bundle is stitched
    together with symlinks between Contents/Frameworks and Contents/Resources,
    and following them would both double-count the size and risk walking a
    cycle. Symlinks are measured as links, so each payload is counted once.
    """
    files: dict[str, int] = {}
    for dirpath, _dirnames, filenames in os.walk(root, followlinks=False):
        for name in filenames:
            path = Path(dirpath) / name
            files[path.relative_to(root).as_posix()] = \
                os.stat(path, follow_symlinks=False).st_size
    return files


def check_bundle(files: Iterable[str], platform: str) -> list[str]:
    """Problems with a build's file list: every load-bearing pattern must
    match something, and no excluded-on-purpose one may."""
    names = list(files)
    problems = [f"missing load-bearing file: {pattern}"
                for pattern in LOAD_BEARING.get(platform, [])
                if not any(fnmatch(rel, pattern) for rel in names)]
    for pattern, reason in EXCLUDED_ON_PURPOSE.get(platform, {}).items():
        problems += [f"{rel} must not be bundled ({reason})"
                     for rel in names if fnmatch(rel, pattern)]
    return problems


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--skip-sync", action="store_true",
                        help="reuse the current environment (CI installs separately)")
    args = parser.parse_args()

    if not args.skip_sync:
        run(["uv", "sync", "--all-extras"])
    run(["uv", "run", "pyinstaller", "--noconfirm",
         str(REPO / "packaging" / "cadent.spec"),
         "--distpath", str(REPO / "dist"), "--workpath", str(REPO / "build")])

    if not DIST.exists():
        print(f"BUILD INCOMPLETE — {DIST} was never produced", file=sys.stderr)
        return 1

    files = collected(DIST)
    problems = check_bundle(files, "linux" if sys.platform.startswith("linux")
                            else sys.platform)
    if problems:
        print("BUILD INCOMPLETE:", file=sys.stderr)
        for problem in problems:
            print(f"  {problem}", file=sys.stderr)
        return 1

    total = sum(files.values())
    print(f"OK: {DIST} ({total / 1_000_000:.0f} MB)")
    print("Next: python scripts/smoke_frozen.py")
    return 0


if __name__ == "__main__":
    sys.exit(main())
