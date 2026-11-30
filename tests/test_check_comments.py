"""scripts/check_comments.py: the gate that keeps comments out of the source."""

import importlib.util
import sys
import textwrap
from pathlib import Path

import pytest

_spec = importlib.util.spec_from_file_location(
    "check_comments", Path(__file__).parent.parent / "scripts" / "check_comments.py"
)
check_comments = importlib.util.module_from_spec(_spec)
sys.modules["check_comments"] = check_comments
_spec.loader.exec_module(check_comments)


def lines_flagged(source: str) -> list[int]:
    found = check_comments.violations(Path("example.py"), textwrap.dedent(source))
    return [v.line for v in found]


@pytest.mark.parametrize(
    "source",
    [
        "#!/usr/bin/env python3\nx = 1\n",
        "# -*- coding: utf-8 -*-\nx = 1\n",
        "#!/usr/bin/env python3\n# coding: utf-8\nx = 1\n",
        "# Copyright 2026 Alpine Summit Studios LLC\n# All rights reserved.\nx = 1\n",
        "# SPDX-License-Identifier: MIT\nx = 1\n",
        '# /// script\n# requires-python = ">=3.11"\n# dependencies = []\n# ///\nx = 1\n',
        "import os  # noqa: F401\n",
        "import os  # noqa: F401, E402\n",
        "# ruff: noqa: E501\nx = 1\n",
        "x = f()  # type: ignore[attr-defined]\n",
        "x = f()  # pyright: ignore[reportUnknownMemberType]\n",
        "# mypy: disable-error-code=misc\nx = 1\n",
        "if x:  # pragma: no cover\n    pass\n",
        "# fmt: off\nx = [1,2]\n# fmt: on\n",
        "x = [1,2]  # fmt: skip\n",
        "x = f()  # type: ignore[misc]  # noqa: E501\n",
        "# The OS caps this at 255 bytes.\n# https://learn.microsoft.com/windows/win32/fileio/naming-a-file\nx = 255\n",
        "x = 255  # see https://bugs.python.org/issue1234\n",
    ],
)
def test_kept_comments_pass(source):
    assert lines_flagged(source) == []


@pytest.mark.parametrize(
    "source, flagged",
    [
        ("x = 1  # set x\n", [1]),
        ("# Load the config\nx = 1\n", [1]),
        ("x = 1\n# ---- helpers ----\n", [2]),
        ("# TODO: make this faster\nx = 1\n", [1]),
        ("# x = old_value()\nx = 1\n", [1]),
        ("import os  # noqa\n", [1]),
        ("import os  # noqa: F401 (needed for side effects)\n", [1]),
        ("x = f()  # type: ignore\n", [1]),
        ("x = f()  # pyright: ignore\n", [1]),
        ("x = 1\n# Copyright 2026 somebody\n", [2]),
        ("# Copyright 2026 somebody\n\n# not part of the header\nx = 1\n", [3]),
        ("# IMPORTANT: do not remove\nx = 1\n# fine for now\n", [1, 3]),
        ("# /// script\n# dependencies = []\nx = 1\n", [1, 2]),
        ("# noqa: E402\n# because the path is patched first\nimport os\n", [2]),
    ],
)
def test_other_comments_fail(source, flagged):
    assert lines_flagged(source) == flagged


def test_public_docstrings_pass():
    source = '''
        """Module docstring."""

        def run():
            """Public function."""

        class Engine:
            """Public class."""

            def start(self):
                """Public method of a public class."""

        if True:
            def guarded():
                """Still module level."""
    '''
    assert lines_flagged(source) == []


def test_private_and_nested_docstrings_fail():
    source = '''
        def _helper():
            """Private function."""

        class _Hidden:
            """Private class."""

            def run(self):
                """Method of a private class."""

        class Engine:
            def _tick(self):
                """Private method."""

            def __enter__(self):
                """Dunder method."""

            class Inner:
                """Nested class."""

        def outer():
            def inner():
                """Nested function."""
    '''
    assert lines_flagged(source) == [3, 6, 9, 13, 16, 19, 23]


def test_strings_that_look_like_comments_are_not_comments():
    assert lines_flagged('x = "# not a comment"\n') == []


def test_main_reports_each_violation_and_fails(tmp_path, capsys):
    clean = tmp_path / "clean.py"
    clean.write_text("x = 1\n")
    dirty = tmp_path / "pkg" / "dirty.py"
    dirty.parent.mkdir()
    dirty.write_text("x = 1  # narration\n")
    vendored = tmp_path / ".claude" / "skill.py"
    vendored.parent.mkdir()
    vendored.write_text("x = 1  # vendored, not ours\n")

    assert check_comments.main([str(clean)]) == 0
    assert check_comments.main([str(tmp_path)]) == 1
    out = capsys.readouterr().out
    assert f"{dirty}:1:" in out
    assert "skill.py" not in out


def test_the_repo_has_no_comments_outside_the_kept_kinds(capsys):
    assert check_comments.main([]) == 0, capsys.readouterr().out
