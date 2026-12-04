#!/usr/bin/env python3
"""Require every registered diagnostic code to be exercised by a test surface.

`crates/ds-diag/src/code.rs` is the one authority on the codes the compiler can
emit, but no line ties a row to the suite that pins it: a refusal lands with no
test naming it, and its code, span, or message then drifts unseen.

The gate derives the code set from the registry table itself and collects the
codes the test surfaces pin — every file under `crates/*/tests/` (integration
tests, fixtures, goldens), every `#[cfg(test)]` module inside `crates/*/src/`,
and every `conformance/` item — accepting either spelling a test uses: the
`DSnnnn` string or the `ErrorCode::<Variant>` path. A code no surface pins fails
the gate by name. The rows the registry reserves with no minting site ride an
explicit allowlist carrying its reason; an allowlisted row that the compiler's
sources spell or a test pins fails the gate until it leaves the list.

Usage:
  python tools/check_error_code_coverage.py [--root DIR]
  python tools/check_error_code_coverage.py --self-test

Stdlib only, Python 3.9+.
"""

from __future__ import annotations

import argparse
import re
import runpy
import sys
from pathlib import Path

REGISTRY = "crates/ds-diag/src/code.rs"

# One row of the `error_codes!` table: `<Variant> => "DSnnnn", <Class>,`.
ROW = re.compile(r'^\s*(?P<variant>[A-Z]\w*)\s*=>\s*"(?P<code>DS\d{4})"\s*,', re.MULTILINE)
# A source file's first test marker: its surface starts there, so prose above
# the marker never counts as a pin.
TEST_MARKER = re.compile(r"#\[cfg\((?:all\()?test")
CODE_STRING = re.compile(r"\bDS\d{4}\b")
QUALIFIED = re.compile(r"ErrorCode::(?P<variant>[A-Za-z_]\w*)")

# Rows the registry marks `Reserved (no minting site)`: no construct reaches
# them, so no test can. Each entry states why, and the gate above rejects an
# entry the compiler's sources spell or a test pins.
RESERVED = {
    "DS2024": "reserved: every entered derive family expands, so a name outside the table refuses as DS2025",
    "DS3003": "reserved: a second use of a `~Copyable` value refuses as DS3001, a window escape as DS3005",
    "DS4005": "reserved: the resolution seam renders a cross-package cycle as a bare message",
    "DS4006": "reserved: the resolution seam renders a missing dependency as a bare message",
    "DS4015": "reserved: the resolution seam renders an unsatisfiable version bound as a bare message",
    "DS4016": "reserved: the resolution seam renders a content-hash disagreement as a bare message",
}


def _configure_streams() -> None:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except (OSError, ValueError):
                pass


def _read(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace")


def parse_registry(text: str) -> list[tuple[str, str]]:
    """The `(variant, code)` rows of the `error_codes!` table, in table order."""
    opened = text.find("error_codes! {")
    if opened < 0:
        return []
    closed = text.find("\n}\n", opened)
    body = text[opened : closed if closed >= 0 else len(text)]
    return [(row.group("variant"), row.group("code")) for row in ROW.finditer(body)]


def spelled_codes(text: str, by_variant: dict[str, str]) -> set[str]:
    """The codes one text spells, as an `DSnnnn` string or an `ErrorCode::<Variant>` path."""
    found = {code for code in CODE_STRING.findall(text) if code in by_variant.values()}
    found.update(
        code for variant in QUALIFIED.findall(text) if (code := by_variant.get(variant))
    )
    return found


def _files(directory: Path):
    """Every file below `directory`, in a stable order."""
    if not directory.is_dir():
        return
    for path in sorted(directory.rglob("*")):
        if path.is_file():
            yield path


def surfaces(root: Path):
    """`(path, text)` per test surface: test dirs, in-source test modules, corpus items.

    The registry stays out: its own snapshot test lists every row without
    exercising one, which would cover the whole table by itself.
    """
    for crate in sorted((root / "crates").glob("*")):
        for path in _files(crate / "tests"):
            yield path, _read(path)
        for path in _files(crate / "src"):
            if path.suffix != ".rs" or path.relative_to(root).as_posix() == REGISTRY:
                continue
            text = _read(path)
            marker = TEST_MARKER.search(text)
            if marker is not None:
                yield path, text[marker.start() :]
    for path in _files(root / "conformance"):
        yield path, _read(path)


def compiler_sources(root: Path):
    """`(path, text)` per crate source outside the registry: where a code mints."""
    for crate in sorted((root / "crates").glob("*")):
        for path in _files(crate / "src"):
            if path.suffix == ".rs" and path.relative_to(root).as_posix() != REGISTRY:
                yield path, _read(path)


def scan(root: Path):
    """(registry rows, the surface pinning each code, the source spelling each code)."""
    rows = parse_registry(_read(root / REGISTRY))
    by_variant = {variant: code for variant, code in rows}
    pins: dict[str, str] = {}
    for path, text in surfaces(root):
        for code in spelled_codes(text, by_variant):
            pins.setdefault(code, path.relative_to(root).as_posix())
    spellings: dict[str, str] = {}
    for path, text in compiler_sources(root):
        for code in spelled_codes(text, by_variant):
            spellings.setdefault(code, path.relative_to(root).as_posix())
    return rows, pins, spellings


def drift(rows, pins, spellings, reserved) -> list[str]:
    """Every code no surface pins outside the allowlist, and every stale allowlist row."""
    problems = []
    codes = [code for _, code in rows]
    for variant, code in rows:
        if code not in pins and code not in reserved:
            problems.append(f"{code} ({variant}) is exercised by no test, golden, or corpus item")
    for code in sorted(reserved):
        reason = reserved[code]
        if code not in codes:
            problems.append(f"the allowlist names {code} ({reason}) but the registry carries no such code")
        elif code in pins:
            problems.append(f"{code} rides the allowlist ({reason}) but {pins[code]} pins it; drop the row")
        elif code in spellings:
            problems.append(
                f"{code} rides the allowlist ({reason}) but {spellings[code]} spells it;"
                " test it and drop the row"
            )
    return problems


def run(root: Path, reserved: dict[str, str] = RESERVED) -> int:
    """The gate over `root`; `reserved` is the allowlist the rows ride."""
    try:
        rows, pins, spellings = scan(root)
    except OSError as err:
        print(f"check_error_code_coverage: cannot read {REGISTRY}: {err}", file=sys.stderr)
        return 1
    if not rows:
        print(f"check_error_code_coverage: {REGISTRY} carries no error_codes! row", file=sys.stderr)
        return 1
    print(f"diagnostic codes: {len(rows)} derived from {REGISTRY}")
    for thousands in "1234":
        carried = [code for _, code in rows if code[2] == thousands]
        if not carried:
            continue
        covered = sum(1 for code in carried if code in pins or code in reserved)
        print(f"  DS{thousands}xxx: {covered}/{len(carried)} pinned or reserved")
    problems = drift(rows, pins, spellings, reserved)
    for line in problems:
        print(f"check_error_code_coverage: {line}", file=sys.stderr)
    if problems:
        return 1
    print(
        f"every diagnostic code is pinned by a test, golden, or corpus item:"
        f" {len(pins)} pinned, {len(reserved)} reserved"
    )
    return 0


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(
        description="Require every registered diagnostic code to be exercised by a test surface."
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
        help="run the self-test (tools/test_check_error_code_coverage.py) and exit",
    )
    args = parser.parse_args(argv)
    if args.self_test:
        runpy.run_path(
            str(Path(__file__).resolve().parent / "test_check_error_code_coverage.py"),
            run_name="__main__",
        )
        return 0
    _configure_streams()
    return run(args.root.resolve())


if __name__ == "__main__":
    sys.exit(main())
