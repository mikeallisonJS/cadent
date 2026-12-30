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
    "win32": {
        "Cadent.exe": "the app itself",
        "_internal/ctranslate2/ctranslate2.dll": "faster-whisper cannot transcribe without it",
        "_internal/llama_cpp/lib/llama.dll": "the cleanup model cannot load without it",
        "_internal/llama_cpp/lib/ggml-vulkan.dll": "GPU inference for the cleanup model",
        "_internal/transcribe_cpp_native/_native/transcribe.dll": "the transcribe.cpp engine cannot load without it",
        "_internal/transcribe_cpp_native/_native/ggml-vulkan.dll": "GPU inference for the transcribe.cpp engine",
        "_internal/faster_whisper/assets/silero_vad_v6.onnx": "voice activity detection fails at runtime",
        "_internal/onnxruntime/capi/DirectML.dll": "GPU inference for onnxruntime on Windows",
        "_internal/onnx_asr/preprocessors/data/nemo128.onnx": "the onnx_asr preprocessor fails at runtime",
        "_internal/PySide6/plugins/platforms/qwindows.dll": "Qt cannot open a window without it",
        "_internal/_sounddevice_data/portaudio-binaries/libportaudio64bit.dll": "no audio capture without it",
    },
    "darwin": {
        "Contents/MacOS/Cadent": "the app itself",
        "*/libctranslate2*.dylib": "faster-whisper cannot transcribe without it",
        "*/llama_cpp/lib/libllama*.dylib": "the cleanup model cannot load without it",
        "*/llama_cpp/lib/libggml-metal*.dylib": "GPU inference for the cleanup model",
        "*/transcribe_cpp_native/_native/libtranscribe.dylib": "the transcribe.cpp engine cannot load without it",
        "*/faster_whisper/assets/silero_vad_v6.onnx": "voice activity detection fails at runtime",
        "*/onnx_asr/preprocessors/data/nemo128.onnx": "the onnx_asr preprocessor fails at runtime",
        "*/platforms/libqcocoa.dylib": "Qt cannot open a window without it",
        "*/_sounddevice_data/portaudio-binaries/libportaudio*.dylib": "no audio capture without it",
    },
    "linux": {
        "Cadent": "the app itself",
        "*/libctranslate2*.so*": "faster-whisper cannot transcribe without it",
        "*/llama_cpp/lib/libllama.so": "the cleanup model cannot load without it",
        "*/llama_cpp/lib/libggml-vulkan.so": "GPU inference for the cleanup model",
        "*/faster_whisper/assets/silero_vad_v6.onnx": "voice activity detection fails at runtime",
        "*/onnx_asr/preprocessors/data/nemo128.onnx": "the onnx_asr preprocessor fails at runtime",
        "*/transcribe_cpp_native/_native/libtranscribe.so": "the transcribe.cpp engine cannot load without it",
        "*/onnxruntime/capi/libonnxruntime_providers_cuda.so": "CUDA inference for onnxruntime",
        "*/platforms/libqxcb.so": "Qt cannot open a window under X11 without it",
        "*/platforms/libqwayland-generic.so": "Qt cannot open a window under Wayland without it",
        "*/wayland-shell-integration/libxdg-shell.so": "Wayland windows cannot be shown without it",
        "*/libportaudio.so*": "no audio capture without it",
    },
}

EXCLUDED_ON_PURPOSE = {
    "linux": {
        "*/libasound.so*": "alsa-lib must come from the host",
    },
}


def run(cmd: list[str]) -> None:
    print(f"+ {' '.join(cmd)}", flush=True)
    subprocess.run(cmd, cwd=REPO, check=True)


def sync_full_environment() -> None:
    run(["uv", "sync", "--all-extras"])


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
    problems = [f"missing load-bearing file: {pattern} ({reason})"
                for pattern, reason in LOAD_BEARING.get(platform, {}).items()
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
        sync_full_environment()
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
