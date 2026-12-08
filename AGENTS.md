# Cadent — Agent Instructions

## Agent skills

### Issue tracker

Issues and specs live as GitHub Issues on this repo, managed with the `gh` CLI. See `docs/agents/issue-tracker.md`.

Numeric references already present in docstrings, ADRs and specs (`#45`, `#130`, `ADR 0004`, …) predate this repository and do **not** resolve against its tracker — a `#130` here is not the `#130` a docstring means. Treat them as historical labels for decisions, which the surrounding prose always states in full. Don't "fix" them into links, and don't renumber against them. Code comments that carried them were removed under the No comments rule below; that rule, not this note, decides whether a comment stays.

### Triage labels

The five canonical triage roles are used as-is: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Releases

Every PR that touches code adds a changelog fragment in `changelog.d/`; a
bot-maintained release PR aggregates them and merging it ships. See
`docs/agents/releases.md`.

### No comments

Python source (`cadent/`, `packaging/`, `scripts/`, `tests/`) carries code and docstrings only. Four kinds of comment may stay: a license header, a tool directive naming its rule (`# noqa: E402`, `# type: ignore[code]`, `# pragma: no cover`, …), a docstring on a module, on a public module-level class or function, or on a public method of a public class, and a comment whose `http(s)://` link points at the outside constraint the code works around. When code needs a comment to make sense, change the code: rename, extract, add a type or write a test. `scripts/check_comments.py` enforces this in `pytest` and in CI. Run `uv run python scripts/check_comments.py` to list violations.

A platform-only test module is named `tests/test_linux_*.py`, `tests/test_win32_*.py` or `tests/test_darwin_*.py` and skips at its top; ruff's `per-file-ignores` already covers the imports below the skip, so they take no `noqa`.

### Domain docs

Single-context layout — one `GLOSSARY.md` at the repo root plus `docs/adr/` for architectural decisions. See `docs/agents/domain.md`.
