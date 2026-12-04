#!/usr/bin/env python3
"""Self-test for check_decision_count.py. Run directly: python tools/test_check_decision_count.py

Feeds the drift checker fabricated records (shuffled headings, a landed id, a
widened range, a shifted total, a repeated id, a malformed range) and walks a
fabricated tree with the three prose sites. pytest-free, stdlib only, fast;
exits nonzero on the first failed assertion.
"""

from __future__ import annotations

import contextlib
import importlib.util
import io
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location("check_decision_count", HERE / "check_decision_count.py")
cdc = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(cdc)

# A record whose headings sit out of order the way the real one groups them.
RECORD = (
    "# fabricated record\n"
    "\n"
    "Status: the working record (4 points: A1-A2, B1-B2), authored 2026-11-08.\n"
    "\n"
    "## 0. Author supplements\n"
    "\n"
    "- **A1 — one.** text\n"
    "- **A2 — two.** text\n"
    "\n"
    "## 1. Type system\n"
    "\n"
    "### B1 — one\n"
    "\n"
    "text\n"
    "\n"
    "### B2 — two\n"
    "\n"
    "text\n"
)

PROSE = {
    "README.md": "- [docs/en/design-decisions.md] — the record of all 4 language decisions.\n",
    "docs/README.md": "| `design-decisions.md` | The record (4 points, A1-H7, plus rulings). |\n",
    "AGENTS.md": "- `docs/en/design-decisions.md` 是权威工作记录（全部 4 个决策点）。\n",
}


def totals(at: dict[str, int]) -> list[tuple[str, int]]:
    """One (path, total) per prose site, `at` overriding the fixtures."""
    return [(path, at.get(path, 4)) for path in PROSE]


def problems(record: str = RECORD, at: dict[str, int] = {}) -> list[str]:
    return cdc.drift(record, totals(at))


def assert_clean(record: str, at: dict[str, int] = {}) -> None:
    got = problems(record, at)
    assert got == [], f"a consistent record raised {got}"


def assert_blames(record: str, needle: str, at: dict[str, int] = {}) -> None:
    got = problems(record, at)
    assert any(needle in line for line in got), f"no line names {needle!r}: {got}"
    print(f"ok: {needle}")


def test_parse() -> None:
    stated, spans, bad = cdc.parse_status(RECORD)
    assert (stated, bad) == (4, []), (stated, bad)
    assert spans == {"A": (1, 2), "B": (1, 2)}, spans
    assert cdc.parse_ids(RECORD) == [("A", 1), ("A", 2), ("B", 1), ("B", 2)], cdc.parse_ids(RECORD)
    print("ok: status line and id parse")


def test_clean() -> None:
    assert_clean(RECORD)
    print("ok: shuffled headings are no drift")
    # The repository's own record and prose: the gate over its own input.
    root = HERE.parent
    record = (root / cdc.RECORD).read_text(encoding="utf-8")
    got = cdc.drift(record, cdc.prose_totals(root))
    assert got == [], f"the working record drifts: {got}"
    print("ok: the working record agrees with its own status line and prose")


def test_landed_id() -> None:
    landed = RECORD.replace("### B2 — two\n", "### B2 — two\n\ntext\n\n### B3 — three\n")
    assert_blames(landed, "B3 falls outside the stated B1-B2")
    assert_blames(landed, "B1-B2 names 2 ids but the record carries 3")


def test_widened_range() -> None:
    assert_blames(RECORD.replace("B1-B2", "B1-B3"), "B1-B3 names 3 ids but the record carries 2")


def test_shifted_total() -> None:
    assert_blames(RECORD.replace("(4 points", "(5 points"), "states 5 points but its ranges span 4")


def test_repeated_id() -> None:
    twice = RECORD + "\n### A1 — one again\n\ntext\n"
    assert_blames(twice, "A1 lands more than once")


def test_unstated_letter() -> None:
    assert_blames(RECORD.replace("A1-A2, ", ""), "A decisions land but the status line states no A range")


def test_prose_sites() -> None:
    assert_blames(RECORD, "README.md: states 3 decisions, the record 4", {"README.md": 3})
    assert_blames(RECORD, "AGENTS.md: states no decision total", {"AGENTS.md": None})


def test_status_line() -> None:
    headerless = RECORD.replace(" (4 points: A1-A2, B1-B2)", "")
    assert_blames(headerless, "the status line carries no '(N points: ...)' header")
    assert_blames(RECORD.replace("B1-B2", "B1-Btwo"), "is not '<letter><n>-<letter><n>'")
    assert_blames(RECORD.replace("B1-B2", "B2-B1"), "is not an ascending same-letter span")
    assert_blames(RECORD.replace("B1-B2", "B1-A2"), "is not an ascending same-letter span")


def test_tree(tmp: Path) -> None:
    root = tmp / "repo"
    (root / "docs" / "en").mkdir(parents=True)
    (root / cdc.RECORD).write_text(RECORD, encoding="utf-8")
    for path, text in PROSE.items():
        (root / path).write_text(text, encoding="utf-8")
    assert verdict(root) == 0, "a consistent tree passes"
    (root / "README.md").write_text(PROSE["README.md"].replace("all 4", "all 44"), encoding="utf-8")
    assert verdict(root) == 1, "a drifted prose site fails"
    print("ok: tree verdicts")


def verdict(root: Path) -> int:
    sink = io.StringIO()
    with contextlib.redirect_stdout(sink), contextlib.redirect_stderr(sink):
        return cdc.run(root)


def main() -> None:
    cdc._configure_streams()
    test_parse()
    test_clean()
    test_landed_id()
    test_widened_range()
    test_shifted_total()
    test_repeated_id()
    test_unstated_letter()
    test_prose_sites()
    test_status_line()
    with tempfile.TemporaryDirectory(prefix="check_decision_count_selftest_") as td:
        test_tree(Path(td))
    print("self-test: all checks passed")


if __name__ == "__main__":
    main()
