"""scripts/sign_windows.py — batching, SDK ordering and the signtool command."""

import importlib.util
import sys
from pathlib import Path

sign_windows_spec = importlib.util.spec_from_file_location(
    "sign_windows", Path(__file__).parent.parent / "scripts" / "sign_windows.py"
)
sign_windows = importlib.util.module_from_spec(sign_windows_spec)
sys.modules["sign_windows"] = sign_windows
sign_windows_spec.loader.exec_module(sign_windows)

SIGNER = sign_windows.Signer(args=["/sha1", "abc"],
                             timestamp_url="http://ts.example", description="test")


def test_sign_command_carries_digest_for_file_and_timestamp(monkeypatch):
    seen = []

    class Result:
        returncode = 0

    monkeypatch.setattr(sign_windows.subprocess, "run",
                        lambda command, **_: seen.append(command) or Result())
    sign_windows.sign("signtool", SIGNER, [Path("a.dll")])
    command = seen[0]
    assert command[command.index("/fd") + 1] == sign_windows.DIGEST
    assert command[command.index("/td") + 1] == sign_windows.DIGEST


def test_batches_stay_under_command_line_limit():
    files = [Path(f"dist/{'x' * 200}{index}.dll") for index in range(500)]
    grouped = sign_windows.batches("signtool", SIGNER, files)
    assert [path for group in grouped for path in group] == files
    assert len(grouped) > 1
    for group in grouped:
        line = " ".join(["signtool", "sign", *SIGNER.args, *map(str, group)])
        assert len(line) < sign_windows.COMMAND_LINE_LIMIT


def test_batches_empty_input():
    assert sign_windows.batches("signtool", SIGNER, []) == []


def test_sdk_version_sorts_numerically():
    names = ["10.0.9.0", "10.0.22621.0", "10.0.19041.0"]
    assert max(names, key=sign_windows.sdk_version) == "10.0.22621.0"
