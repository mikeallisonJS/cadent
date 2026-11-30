"""Fail on any comment the no-comments rule does not keep.

A comment passes when it is a license header, a tool directive, a doc comment on
a public API, or a link (see the "No comments" section of AGENTS.md). Everything
else is reported as ``path:line: reason`` and the exit status is 1.

    uv run python scripts/check_comments.py [PATH ...]

With no paths it checks every ``.py`` file under the repo's source roots.
"""

from __future__ import annotations

import ast
import io
import re
import sys
import tokenize
from collections.abc import Iterable, Iterator
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE_ROOTS = ("cadent", "packaging", "scripts", "tests")
SKIPPED_DIRS = frozenset({".agents", ".claude", ".git", ".venv", "__pycache__"})

_CODES = r"[A-Z]+[0-9]+(?:\s*,\s*[A-Z]+[0-9]+)*"
_RULES = r"\[[\w.-]+(?:\s*,\s*[\w.-]+)*\]"
_DIRECTIVE = re.compile(
    rf"noqa:\s*{_CODES}"
    rf"|ruff:\s*noqa:\s*{_CODES}"
    rf"|type:\s*ignore{_RULES}"
    rf"|pyright:\s*ignore{_RULES}"
    r"|mypy:.*"
    r"|pragma:\s*no\s+cover"
    r"|fmt:\s*(?:off|on|skip)"
)
_CODING = re.compile(r"#.*?coding[:=][ \t]*[-\w.]+")
_LICENSE = re.compile(r"copyright|licen[cs]e|SPDX-License-Identifier", re.IGNORECASE)
_LINK = re.compile(r"https?://")


@dataclass(frozen=True)
class Violation:
    path: Path
    line: int
    reason: str

    def __str__(self) -> str:
        return f"{self.path}:{self.line}: {self.reason}"


@dataclass(frozen=True)
class _Comment:
    line: int
    text: str
    own_line: bool


def violations(path: Path, source: str | None = None) -> list[Violation]:
    """Every comment and docstring in one Python file that the rule rejects."""
    if source is None:
        source = path.read_text(encoding="utf-8")
    found = [
        Violation(path, line, reason)
        for line, reason in [*_comment_violations(source), *_docstring_violations(source)]
    ]
    return sorted(found, key=lambda v: v.line)


def python_files(paths: Iterable[Path]) -> Iterator[Path]:
    """The ``.py`` files under ``paths``, skipping vendored and tool directories."""
    for path in paths:
        if path.is_file():
            yield path
            continue
        for candidate in sorted(path.rglob("*.py")):
            if not SKIPPED_DIRS.intersection(candidate.relative_to(path).parts):
                yield candidate


def main(argv: list[str] | None = None) -> int:
    """Check the given paths, or the source roots, and print each violation."""
    args = sys.argv[1:] if argv is None else argv
    paths = [Path(a) for a in args] or [ROOT / name for name in SOURCE_ROOTS]
    found = [v for file in python_files(paths) for v in violations(file)]
    for violation in found:
        print(violation)
    if found:
        print(f"{len(found)} comment(s) outside the four kept kinds", file=sys.stderr)
        return 1
    return 0


def _comment_violations(source: str) -> Iterator[tuple[int, str]]:
    comments, first_code_line = _scan(source)
    for block in _blocks(comments):
        if any(_LINK.search(c.text) for c in block):
            continue
        if block[0].line < first_code_line and any(_LICENSE.search(c.text) for c in block):
            continue
        for comment in block:
            if not _is_directive(comment, block):
                yield comment.line, "comment is not a license header, directive, or link"


def _scan(source: str) -> tuple[list[_Comment], int]:
    comments: list[_Comment] = []
    first_code_line = sys.maxsize
    lines = source.splitlines()
    skip = {tokenize.COMMENT, tokenize.NL, tokenize.NEWLINE, tokenize.ENCODING,
            tokenize.INDENT, tokenize.DEDENT, tokenize.ENDMARKER}
    for token in tokenize.generate_tokens(io.StringIO(source).readline):
        row, col = token.start
        if token.type == tokenize.COMMENT:
            own_line = not lines[row - 1][:col].strip()
            comments.append(_Comment(row, token.string, own_line))
        elif token.type not in skip:
            first_code_line = min(first_code_line, row)
    return comments, first_code_line


def _blocks(comments: list[_Comment]) -> Iterator[list[_Comment]]:
    block: list[_Comment] = []
    for comment in comments:
        joins = block and comment.own_line and block[-1].own_line
        if joins and comment.line == block[-1].line + 1:
            block.append(comment)
            continue
        if block:
            yield block
        block = [comment]
    if block:
        yield block


def _is_directive(comment: _Comment, block: list[_Comment]) -> bool:
    if comment.line == 1 and comment.text.startswith("#!"):
        return True
    if comment.line <= 2 and _CODING.match(comment.text):
        return True
    if _in_script_metadata(comment, block):
        return True
    segments = [s.strip() for s in comment.text.split("#")[1:]]
    return all(_DIRECTIVE.fullmatch(s) for s in segments)


def _in_script_metadata(comment: _Comment, block: list[_Comment]) -> bool:
    texts = [c.text.rstrip() for c in block]
    if not texts or texts[0] != "# /// script" or "# ///" not in texts[1:]:
        return False
    end = texts.index("# ///", 1)
    return block.index(comment) <= end


def _docstring_violations(source: str) -> Iterator[tuple[int, str]]:
    tree = ast.parse(source)
    yield from _visit(tree, "module")


def _visit(node: ast.AST, scope: str) -> Iterator[tuple[int, str]]:
    for child in ast.iter_child_nodes(node):
        if isinstance(child, ast.ClassDef):
            public = scope == "module" and not child.name.startswith("_")
            yield from _check_docstring(child, public)
            yield from _visit(child, "public-class" if public else "private")
        elif isinstance(child, (ast.FunctionDef, ast.AsyncFunctionDef)):
            public = scope in ("module", "public-class") and not child.name.startswith("_")
            yield from _check_docstring(child, public)
            yield from _visit(child, "private")
        else:
            yield from _visit(child, scope)


def _check_docstring(
    node: ast.ClassDef | ast.FunctionDef | ast.AsyncFunctionDef, public: bool
) -> Iterator[tuple[int, str]]:
    if not public and ast.get_docstring(node, clean=False) is not None:
        yield node.body[0].lineno, f"docstring on private or nested `{node.name}`"


if __name__ == "__main__":
    sys.exit(main())
