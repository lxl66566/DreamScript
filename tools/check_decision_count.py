#!/usr/bin/env python3
"""Derive the decision-point total from the record's own headings.

`docs/en/design-decisions.md` states its own size twice over: the status line
carries a total plus one id range per letter, and three reader-facing files
repeat that total as prose. No line ties those numbers to the decisions
themselves, so a decision landing without its header edit drifts every one of
them silently.

The gate derives the ids from the record itself (the `### <letter><n>` headings
plus the `- **<letter><n>` supplement bullets) and fails when

  - an id falls outside its letter's stated range, or a range's width differs
    from the ids that letter carries
  - the ranges do not sum to the stated total
  - an id lands twice, or a reader-facing file carries another total

Heading order is never asserted: the record groups its decisions by topic,
so a letter's ids sit wherever the topic does.

Usage:
  python tools/check_decision_count.py [--root DIR]
  python tools/check_decision_count.py --self-test

Stdlib only, Python 3.9+.
"""

from __future__ import annotations

import argparse
import re
import runpy
import sys
from pathlib import Path

RECORD = "docs/en/design-decisions.md"

# Each reader-facing file with the line that repeats the total, one capture
# group around the digits.
PROSE = (
    ("README.md", re.compile(r"all (\d+) language decisions")),
    ("docs/README.md", re.compile(r"\((\d+) points, A1-H7[^)]*\)")),
    ("AGENTS.md", re.compile(r"全部 (\d+) 个决策点")),
)

HEADING = re.compile(r"^### ([A-H])(\d+)(?!\d)")
BULLET = re.compile(r"^- \*\*([A-H])(\d+)(?!\d)")
STATUS = re.compile(r"\((\d+) points: ([^)]*)\)")
SPAN = re.compile(r"([A-H])(\d+)-([A-H])(\d+)")


def _configure_streams() -> None:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except (OSError, ValueError):
                pass


def parse_status(text: str):
    """Return (stated total, per-letter spans, problems) from the status line."""
    match = STATUS.search(text)
    if match is None:
        return None, {}, ["the status line carries no '(N points: ...)' header"]
    spans = {}
    problems = []
    for token in match.group(2).split(","):
        span = SPAN.fullmatch(token.strip())
        if span is None:
            problems.append(f"status range '{token.strip()}' is not '<letter><n>-<letter><n>'")
            continue
        low_letter, low, high_letter, high = span.groups()
        if low_letter != high_letter or int(low) > int(high):
            problems.append(f"status range '{token.strip()}' is not an ascending same-letter span")
            continue
        spans[low_letter] = (int(low), int(high))
    return int(match.group(1)), spans, problems


def parse_ids(text: str):
    """Return the (letter, number) decisions the record's own lines carry."""
    ids = []
    for line in text.splitlines():
        match = HEADING.match(line) or BULLET.match(line)
        if match is not None:
            ids.append((match.group(1), int(match.group(2))))
    return ids


def drift(record: str, totals) -> list[str]:
    """Every disagreement between the record, its status line and the prose sites.

    `totals` holds one (path, stated total or None) per reader-facing file.
    """
    stated, spans, problems = parse_status(record)
    landed = {}
    for letter, number in parse_ids(record):
        landed.setdefault(letter, []).append(number)

    for letter, numbers in sorted(landed.items()):
        repeats = sorted({n for n in numbers if numbers.count(n) > 1})
        if repeats:
            named = ", ".join(f"{letter}{n}" for n in repeats)
            problems.append(f"{named} lands more than once")

    if stated is None:
        return problems

    width = sum(high - low + 1 for low, high in spans.values())
    if width != stated:
        problems.append(f"the status line states {stated} points but its ranges span {width}")
    for letter, (low, high) in sorted(spans.items()):
        numbers = landed.get(letter, [])
        stray = sorted(n for n in numbers if not low <= n <= high)
        if stray:
            named = ", ".join(f"{letter}{n}" for n in stray)
            problems.append(f"{named} falls outside the stated {letter}{low}-{letter}{high}")
        if len(numbers) != high - low + 1:
            problems.append(
                f"{letter}{low}-{letter}{high} names {high - low + 1} ids"
                f" but the record carries {len(numbers)}"
            )
    for letter in sorted(landed):
        if letter not in spans:
            problems.append(f"{letter} decisions land but the status line states no {letter} range")

    for path, total in totals:
        if total is None:
            problems.append(f"{path}: states no decision total")
        elif total != stated:
            problems.append(f"{path}: states {total} decisions, the record {stated}")
    return problems


def prose_totals(root: Path):
    """Return one (path, stated total or None) per reader-facing file."""
    totals = []
    for path, pattern in PROSE:
        try:
            text = (root / path).read_text(encoding="utf-8", errors="replace")
        except OSError as err:
            print(f"check_decision_count: cannot read {path}: {err}", file=sys.stderr)
            totals.append((path, None))
            continue
        match = pattern.search(text)
        totals.append((path, int(match.group(1)) if match else None))
    return totals


def run(root: Path) -> int:
    try:
        record = (root / RECORD).read_text(encoding="utf-8", errors="replace")
    except OSError as err:
        print(f"check_decision_count: cannot read {RECORD}: {err}", file=sys.stderr)
        return 1
    stated, spans, _ = parse_status(record)
    landed = parse_ids(record)
    print(f"decision points: {len(landed)} derived from {RECORD}")
    for letter, (low, high) in sorted(spans.items()):
        have = sum(1 for carried, _ in landed if carried == letter)
        print(f"  {letter}: {have} (stated {letter}{low}-{letter}{high})")
    problems = drift(record, prose_totals(root))
    for line in problems:
        print(f"check_decision_count: {line}", file=sys.stderr)
    if problems:
        return 1
    print(f"the status line and every prose site agree on {stated} decisions")
    return 0


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(
        description="Derive the decision-point total from the record's headings."
    )
    parser.add_argument(
        "--root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="repository root to read (default: this script's parent)",
    )
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="run the self-test (tools/test_check_decision_count.py) and exit",
    )
    args = parser.parse_args(argv)
    if args.self_test:
        runpy.run_path(
            str(Path(__file__).resolve().parent / "test_check_decision_count.py"),
            run_name="__main__",
        )
        return 0
    _configure_streams()
    return run(args.root.resolve())


if __name__ == "__main__":
    sys.exit(main())
