"""Smoke-check the frozen build (#47): the app starts, stays up, and holds
the single-instance guard. Dictating into a real app stays a human step —
this proves the bundle launches, not that the mic works.

Usage: python scripts/smoke_frozen.py  (after scripts/build.py; quit any
running Cadent first — the guard is per-session on both OSes)

macOS runs the executable inside the bundle rather than `open -a` (#171): a
launched .app returns immediately and tells us nothing about the process, and
the second-instance check needs a real exit code.

`--gguf PATH` adds the speech worker: the app runs paused, on a throwaway data
directory holding that one transcribe.cpp model, and the check waits for its log
to say where the worker's model landed. The file name must be a model id from
`cadent/models.py`.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

DIST = Path(__file__).resolve().parent.parent / "dist"
IS_DARWIN = sys.platform == "darwin"

EXE = (DIST / "Cadent.app" / "Contents" / "MacOS" / "Cadent" if IS_DARWIN
       else DIST / "Cadent" / "Cadent.exe")
LOG_HINT = ("~/Library/Application Support/Cadent/cadent.log" if IS_DARWIN
            else "%LOCALAPPDATA%/Cadent/cadent.log")
STARTUP_GRACE_S = 20
SPEECH_LOAD_GRACE_S = 60
WORKER_LANDED = "speech model loaded on "


def fail(msg: str) -> int:
    print(f"SMOKE FAIL: {msg}", file=sys.stderr)
    return 1


def isolated_environment(root: Path) -> tuple[dict[str, str], Path]:
    """An environment whose Cadent data directory is under `root`, and that
    directory."""
    if sys.platform == "win32":
        return {**os.environ, "WIN_PD_OVERRIDE_LOCAL_APPDATA": str(root)}, root / "Cadent"
    if IS_DARWIN:
        return ({**os.environ, "HOME": str(root)},
                root / "Library" / "Application Support" / "Cadent")
    return {**os.environ, "XDG_DATA_HOME": str(root)}, root / "Cadent"


def landed_device(log_file: Path) -> str | None:
    if not log_file.exists():
        return None
    for line in log_file.read_text(encoding="utf-8", errors="replace").splitlines():
        if WORKER_LANDED in line:
            return line.split(WORKER_LANDED, 1)[1]
    return None


def check_speech_worker(gguf: Path) -> int:
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as temp:
        env, data_dir = isolated_environment(Path(temp))
        weights = data_dir / "models" / "transcribe-cpp"
        weights.mkdir(parents=True)
        shutil.copy(gguf, weights / gguf.name)
        (data_dir / "config.json").write_text(json.dumps({
            "stt_engine": "transcribe-cpp", "stt_model": gguf.name,
            "paused": True, "setup_complete": True, "history_enabled": False,
        }), encoding="utf-8")

        started = time.monotonic()
        proc = subprocess.Popen([str(EXE)], env=env)
        landed = None
        try:
            while landed is None and time.monotonic() - started < SPEECH_LOAD_GRACE_S:
                if proc.poll() is not None:
                    return fail(f"app exited {proc.returncode} before its speech "
                                "worker loaded (is another Cadent running?)")
                landed = landed_device(data_dir / "cadent.log")
                time.sleep(0.1)
        finally:
            proc.terminate()
            proc.wait(timeout=10)
        if landed is None:
            return fail(f"no speech worker after {SPEECH_LOAD_GRACE_S}s")
        print(f"SMOKE OK: speech worker loaded on {landed}, "
              f"{time.monotonic() - started:.1f}s after launch.")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--gguf", type=Path,
                        help="check only the speech worker, with this model")
    args = parser.parse_args()
    if not EXE.exists():
        return fail(f"{EXE} not found — run scripts/build.py first")
    if args.gguf is not None:
        return check_speech_worker(args.gguf)

    proc = subprocess.Popen([str(EXE)])
    deadline = time.monotonic() + STARTUP_GRACE_S
    while time.monotonic() < deadline:
        code = proc.poll()
        if code == 1:
            return fail("app exited 1 immediately — another Cadent is "
                        "already running; quit it and retry")
        if code is not None:
            return fail(f"app died during startup (exit code {code}) — "
                        f"see {LOG_HINT}")
        time.sleep(0.5)

    second = subprocess.run([str(EXE)], timeout=30)
    if second.returncode != 1:
        proc.terminate()
        return fail(f"second instance exited {second.returncode}, expected 1 "
                    "(single-instance guard not held)")

    proc.terminate()
    try:
        proc.wait(timeout=10)
    except subprocess.TimeoutExpired:
        proc.kill()
    print(f"SMOKE OK: launched, alive after {STARTUP_GRACE_S}s, guard held.")
    print("Manual step: run the exe and dictate once (raw + flow).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
