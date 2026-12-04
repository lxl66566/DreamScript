#!/usr/bin/env python3
"""Self-test for check_error_code_coverage.py. Run directly: python tools/test_check_error_code_coverage.py

Feeds the coverage gate a fabricated registry beside a fabricated tree — an
integration test, a corpus item, a golden, and an in-source test module whose
prose above the marker names two further codes — and asserts what each surface
pins: a removed surface names its code, prose above a marker pins nothing, and
every stale allowlist row (a code the registry does not carry, one the
compiler's sources spell, one a test pins) is named. pytest-free, stdlib only,
fast; exits nonzero on the first failed assertion.
"""

from __future__ import annotations

import contextlib
import importlib.util
import io
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location(
    "check_error_code_coverage", HERE / "check_error_code_coverage.py"
)
cec = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(cec)

REGISTRY = (
    "//! fabricated registry\n"
    "\n"
    "error_codes! {\n"
    "    /// Token not valid at this position.\n"
    '    UnexpectedToken => "DS1001", Parse,\n'
    "    /// Input ended while a construct was still open.\n"
    '    UnexpectedEof => "DS1002", Parse,\n'
    "    /// Value's type is not contained in the expected type.\n"
    '    TypeMismatch => "DS2001", Type,\n'
    "    /// Inference could not pin a type; there is no `any` fallback.\n"
    '    InferenceFailed => "DS2002", Type,\n'
    "    /// Reserved (no minting site): nothing mints it.\n"
    '    LinearCopy => "DS3003", Linearity,\n'
    "}\n"
)

# The module's prose names both DS2002 and InferenceFailed above the marker;
# only the test tail pins DS2001.
WORKER = (
    "//! The worker.\n"
    "//!\n"
    "//! A refused spawn renders as `DS2002` and `ErrorCode::InferenceFailed`.\n"
    "\n"
    "fn run() {}\n"
    "\n"
    "#[cfg(test)]\n"
    "mod tests {\n"
    "    #[test]\n"
    "    fn a_typed_mismatch_refuses() {\n"
    "        assert_eq!(diags[0].code, ErrorCode::TypeMismatch);\n"
    "    }\n"
    "}\n"
)

GOLDEN = "crates/ds-cli/tests/goldens/refusal.json"
CORPUS = "conformance/refusal.ds"
GATE = "crates/ds-check/tests/gate.rs"
SOURCE = "crates/ds-parse/src/worker.rs"

FILES = {
    "crates/ds-diag/src/code.rs": REGISTRY,
    GATE: "assert_eq!(diags[0].code, ErrorCode::UnexpectedToken);\n",
    GOLDEN: '{"code":"DS2002"}\n',
    SOURCE: WORKER,
    CORPUS: "// main: stage: reject the shape answers DS1002\n",
}


def build(root: Path) -> None:
    for rel, text in FILES.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")


def problems(root: Path, reserved=None) -> list[str]:
    """The gate's problems over `root`, `reserved` defaulting to no allowlist row."""
    rows, pins, spellings = cec.scan(root)
    return cec.drift(rows, pins, spellings, {} if reserved is None else reserved)


def verdict(root: Path, reserved=None) -> int:
    """The gate's exit status over `root` under the fixture's allowlist."""
    sink = io.StringIO()
    with contextlib.redirect_stdout(sink), contextlib.redirect_stderr(sink):
        return cec.run(root, {} if reserved is None else reserved)


def assert_clean(root: Path, reserved=None) -> None:
    got = problems(root, reserved)
    assert got == [], f"a consistent tree raised {got}"


def assert_blames(root: Path, needle: str, reserved=None) -> None:
    got = problems(root, reserved)
    assert any(needle in line for line in got), f"no line names {needle!r}: {got}"
    print(f"ok: {needle}")


def tree(tmp: Path):
    """A fabricated repository root holding the fixture tree."""
    root = tmp / "repo"
    build(root)
    return root


def test_parse() -> None:
    rows = cec.parse_registry(REGISTRY)
    assert rows == [
        ("UnexpectedToken", "DS1001"),
        ("UnexpectedEof", "DS1002"),
        ("TypeMismatch", "DS2001"),
        ("InferenceFailed", "DS2002"),
        ("LinearCopy", "DS3003"),
    ], rows
    assert cec.parse_registry("//! no table here\n") == []
    print("ok: registry rows parse")


def test_clean(tmp: Path) -> None:
    root = tree(tmp)
    reserved = {"DS3003": "reserved: nothing mints it"}
    assert_clean(root, reserved)
    assert verdict(root, reserved) == 0, "a consistent tree passes"
    assert_blames(root, "DS3003 (LinearCopy) is exercised by no test", {})
    print("ok: every surface pins its code")


def test_repository(tmp: Path) -> None:
    # The gate over its own input: the working registry and suite.
    root = HERE.parent
    rows, pins, spellings = cec.scan(root)
    assert len(rows) > 100, f"the registry carries {len(rows)} rows"
    assert cec.drift(rows, pins, spellings, cec.RESERVED) == [], cec.drift(
        rows, pins, spellings, cec.RESERVED
    )
    print(f"ok: the repository pins {len(pins)} of {len(rows)} codes")


def test_missing_surfaces(tmp: Path) -> None:
    root = tree(tmp)
    # The removed golden's code is spelled by the worker's prose above its
    # marker, which never counts as a pin.
    (root / GOLDEN).unlink()
    assert_blames(root, "DS2002 (InferenceFailed) is exercised by no test")
    (root / CORPUS).unlink()
    assert_blames(root, "DS1002 (UnexpectedEof) is exercised by no test")
    (root / GATE).unlink()
    assert_blames(root, "DS1001 (UnexpectedToken) is exercised by no test")
    # A source file with no test marker carries no surface at all.
    (root / SOURCE).write_text(
        WORKER.split("#[cfg(test)]")[0], encoding="utf-8"
    )
    assert_blames(root, "DS2001 (TypeMismatch) is exercised by no test")
    assert verdict(root, {}) == 1, "an uncovered code fails"
    print("ok: tree verdicts")


def test_allowlist(tmp: Path) -> None:
    root = tree(tmp)
    assert_blames(root, "but the registry carries no such code", {"DS4999": "no row"})
    # The compiler's sources naming a reserved code means the reservation lifted.
    (root / "crates/ds-check/src/mint.rs").parent.mkdir(parents=True)
    (root / "crates/ds-check/src/mint.rs").write_text(
        "fn code() -> ErrorCode {\n    ErrorCode::LinearCopy\n}\n", encoding="utf-8"
    )
    assert_blames(
        root, "crates/ds-check/src/mint.rs spells it; test it and drop the row",
        {"DS3003": "reserved: nothing mints it"},
    )
    # A test pinning it means the row is already testable.
    path = root / "crates/ds-cli/tests/allowlisted.rs"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("assert_eq!(code, ErrorCode::LinearCopy);\n", encoding="utf-8")
    assert_blames(
        root, "crates/ds-cli/tests/allowlisted.rs pins it; drop the row",
        {"DS3003": "reserved: nothing mints it"},
    )
    print("ok: allowlist rows")


def test_registryless(tmp: Path) -> None:
    root = tmp / "empty"
    (root / "crates/ds-diag/src").mkdir(parents=True)
    (root / cec.REGISTRY).write_text("//! no table here\n", encoding="utf-8")
    assert verdict(root) == 1, "a registry with no table fails"
    print("ok: an empty registry fails")


def main() -> None:
    cec._configure_streams()
    test_parse()
    for test in (test_clean, test_repository, test_missing_surfaces, test_allowlist, test_registryless):
        with tempfile.TemporaryDirectory(prefix="check_error_code_coverage_selftest_") as td:
            test(Path(td))
    print("self-test: all checks passed")


if __name__ == "__main__":
    main()
