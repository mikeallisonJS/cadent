"""What each candidate floor of the cleanup guard would accept and refuse.

usage: uv run --frozen python rust/bench/guard_floor.py

Reads `guard-pairs.json` (what four cleanup models wrote, each judged kept,
trimmed, lost or added) and the pairs in the Rust guard's parity fixture that
today's guard accepts. For every pair today's guard accepts, it measures the
share kept two ways, and counts what a floor at each candidate would refuse:

  plain    words written / words heard, which is what today's floor is on
  spoken   words written / words heard once fillers and a word said twice
           running are left out, which is what the Rust app's floor is on

Today's guard is today's own function, imported from `cadent.cleanup`.
"""

from __future__ import annotations

import json
from pathlib import Path

from cadent.cleanup import FILLERS, _norm_words, diff_guard_ok

HERE = Path(__file__).resolve().parent
CANDIDATES = (0.40, 0.50, 0.55, 0.60, 0.65, 0.70, 0.75, 0.80, 0.85, 0.90)
FIXTURE_JUDGED = {
    "can you pick up milk": "lost",
    "And so my fellow Americans, ask what you can do for your country.": "lost",
}


def said_once(words: list[str]) -> int:
    count, last = 0, None
    for word in words:
        if word in FILLERS or word == last:
            continue
        count, last = count + 1, word
    return count


def shares(raw: str, cleaned: str) -> tuple[float, float]:
    heard, written = _norm_words(raw), _norm_words(cleaned)
    return len(written) / len(heard), len(written) / max(1, said_once(heard))


def main() -> int:
    rows = []
    for pair in json.loads((HERE / "guard-pairs.json").read_text(encoding="utf-8"))["pairs"]:
        rows.append((pair["raw"], pair["cleaned"], pair["judged"], "models"))
    fixture = json.loads((HERE.parent / "src" / "testdata" / "cleanup_parity.json").read_text(encoding="utf-8"))
    for raw, cleaned, accepted, _ in fixture["guard"]:
        if accepted and len(_norm_words(raw)) > 3:
            rows.append((raw, cleaned, FIXTURE_JUDGED.get(cleaned, "kept"), "fixture"))
    accepted = [row for row in rows if diff_guard_ok(row[0], row[1]) and len(_norm_words(row[0])) > 3]
    print(f"{len(rows)} pairs, {len(accepted)} that today's guard accepts and a floor can judge")
    for judged in ("kept", "trimmed", "lost", "added"):
        print(f"  {judged}: {sum(1 for row in accepted if row[2] == judged)}")
    for name, which in (("plain", 0), ("spoken", 1)):
        print(f"\nfloor on the {name} share: refused of each kind")
        print("floor   kept  trimmed  lost  added")
        for floor in CANDIDATES:
            refused = [row for row in accepted if shares(row[0], row[1])[which] < floor]
            counts = [sum(1 for row in refused if row[2] == judged) for judged in ("kept", "trimmed", "lost", "added")]
            print(f"{floor:.2f}   {counts[0]:>4}  {counts[1]:>7}  {counts[2]:>4}  {counts[3]:>5}")
    print("\nthe lowest shares among what today's guard accepts:")
    for row in sorted(accepted, key=lambda row: shares(row[0], row[1])[1])[:16]:
        plain, spoken = shares(row[0], row[1])
        print(f"  spoken {spoken:.3f}  plain {plain:.3f}  {row[2]:<7} {row[1][:70]!r}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
