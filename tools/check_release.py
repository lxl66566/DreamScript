#!/usr/bin/env python3
"""Check the release path's invariants without running a release.

The tagged tree is the one tree no CI leg builds, and a failed tag push costs a
manual re-tag, so the facts that build reads are checked here instead. The
workflow file is parsed and must keep the tag trigger, the write scope a release
creation needs, the packaged binary's crate, its shipped feature, the packed
files, a target-to-runner pairing its matrix can satisfy, and the version guard
that refuses a mis-tagged push before the matrix starts. The version the tree
states must agree across the sources the release reads and the pushed tag must
name it, and the crate graph must admit the order a crates.io publish needs: a
crate published ahead of a dependency never recovers.

Usage:
  python tools/check_release.py [--root DIR]
  python tools/check_release.py --tag v1.2.3
  python tools/check_release.py --self-test

Stdlib only, Python 3.9+.
"""

from __future__ import annotations

import argparse
import json
import re
import runpy
import sys
from pathlib import Path

WORKFLOW = ".github/workflows/release.yml"
EXTENSION = "editors/vscode/package.json"
EXTENSION_IGNORE = "editors/vscode/.vscodeignore"
STD_IDENTITY = "crates/ds-stdlib/src/std_identity.rs"

# The version the reserved bundle's manifest carries, read off the generated row.
STD_VERSION_ROW = re.compile(r'^pub const STD_PACKAGE_VERSION: &str = "(?P<version>[^"]+)";', re.MULTILINE)

# A dependency row's crate name, in either spelling: `ds-abi.workspace = true`
# or `ds-fmt = { path = "../ds-fmt" }`.
DEP_ROW = re.compile(r"^(?P<name>[A-Za-z0-9_-]+)\s*(?:\.\w+\s*)?=")

# The runner a release target is parented by: the OS whose toolchain the tag
# build runs under, native for its own triples and cross for the rest.
RUNNER_OS = (
    ("-linux-", "ubuntu-latest"),
    ("-windows-", "windows-latest"),
    ("-apple-darwin", "macos-latest"),
)


class WorkflowError(Exception):
    """The workflow text is outside the YAML subset a workflow file uses."""


def _strip_comment(line: str) -> str:
    """`line` without its trailing comment, leaving quoted `#` alone."""
    kept = []
    quote = ""
    for index, char in enumerate(line):
        if quote:
            if char == quote:
                quote = ""
        elif char in "'\"":
            quote = char
        elif char == "#" and (index == 0 or line[index - 1] in " \t"):
            break
        kept.append(char)
    return "".join(kept).rstrip()


def _scalar(text: str):
    """A scalar or flow sequence's value, unquoted."""
    text = text.strip()
    if len(text) >= 2 and text[0] == text[-1] and text[0] in "'\"":
        return text[1:-1]
    if text.startswith("[") and text.endswith("]"):
        return [_scalar(item) for item in text[1:-1].split(",") if item.strip()] if text[1:-1].strip() else []
    return text


def _tokens(text: str) -> list[tuple[int, int, str]]:
    """`(line number, indent, body)` for every line carrying content."""
    tokens = []
    for number, raw in enumerate(text.splitlines(), 1):
        line = _strip_comment(raw)
        body = line.lstrip(" \t")
        if not body:
            continue
        indent = line[: len(line) - len(body)]
        if "\t" in indent:
            raise WorkflowError(f"line {number}: tab indentation")
        tokens.append((number, len(indent), body))
    return tokens


def _opens_mapping(text: str) -> bool:
    """Whether a sequence item's own text opens a mapping (`key: value`)."""
    key, colon, _ = text.partition(":")
    return bool(colon) and " " not in key.strip() and bool(key.strip())


def _indented(tokens, index: int, indent: int) -> tuple[str, int]:
    """A literal block scalar's text, dedented to its shallowest line."""
    block = []
    while index < len(tokens) and tokens[index][1] > indent:
        block.append(tokens[index])
        index += 1
    if not block:
        return "", index
    base = min(entry[1] for entry in block)
    return "\n".join(" " * (entry[1] - base) + entry[2] for entry in block), index


def _mapping(tokens, index: int, indent: int) -> tuple[dict, int]:
    result: dict = {}
    while index < len(tokens) and tokens[index][1] == indent and not tokens[index][2].startswith("- "):
        number, _, body = tokens[index]
        key, colon, rest = body.partition(":")
        if not colon or not key.strip() or " " in key.strip():
            raise WorkflowError(f"line {number}: expected 'key: value', got {body!r}")
        key = _scalar(key)
        rest = rest.strip()
        index += 1
        if rest == "|":
            result[key], index = _indented(tokens, index, indent)
        elif rest:
            result[key] = _scalar(rest)
        elif index < len(tokens) and tokens[index][1] > indent:
            result[key], index = _block(tokens, index, tokens[index][1])
        else:
            result[key] = None
    if index < len(tokens) and tokens[index][1] > indent:
        raise WorkflowError(f"line {tokens[index][0]}: unexpected indent")
    return result, index


def _sequence(tokens, index: int, indent: int) -> tuple[list, int]:
    items: list = []
    while index < len(tokens) and tokens[index][1] == indent and tokens[index][2].startswith("- "):
        number, _, body = tokens[index]
        inner = body[2:]
        if not inner.strip():
            index += 1
            if index < len(tokens) and tokens[index][1] > indent:
                value, index = _block(tokens, index, tokens[index][1])
            else:
                value = None
            items.append(value)
        elif not _opens_mapping(inner):
            items.append(_scalar(inner))
            index += 1
        else:
            # An item's own text opens a nested block at the item's column.
            tokens[index] = (number, indent + 2, inner)
            value, index = _block(tokens, index, indent + 2)
            items.append(value)
    return items, index


def _block(tokens, index: int, indent: int):
    if tokens[index][2].startswith("- "):
        return _sequence(tokens, index, indent)
    return _mapping(tokens, index, indent)


def parse_workflow(text: str):
    """The workflow as nested mappings, lists, and scalars."""
    tokens = _tokens(text)
    if not tokens:
        raise WorkflowError("the file carries no content")
    if tokens[0][1] != 0:
        raise WorkflowError(f"line {tokens[0][0]}: the document does not start at column 0")
    value, index = _block(tokens, 0, 0)
    if index != len(tokens):
        raise WorkflowError(f"line {tokens[index][0]}: unexpected indentation")
    return value


def _body(text: str, start: int) -> str:
    """The manifest text from `start` up to the next table header."""
    rest = text[start:]
    end = re.search(r"^\[", rest, re.MULTILINE)
    return rest[: end.start()] if end else rest


def _table(text: str, header: str) -> str:
    """The lines of the TOML table `header`, up to the next table."""
    match = re.search(rf"^\[{re.escape(header)}\]\s*$", text, re.MULTILINE)
    return _body(text, match.end()) if match else ""


def _tables(text: str, header: str) -> list[str]:
    """The lines of every repeated `[[header]]` table, in order."""
    bodies = []
    for match in re.finditer(rf"^\[\[{re.escape(header)}\]\]\s*$", text, re.MULTILINE):
        bodies.append(_body(text, match.end()))
    return bodies


def _row(section: str, key: str):
    """The string a `key = "value"` row names, or None."""
    match = re.search(rf'^{re.escape(key)}\s*=\s*"(?P<value>[^"]*)"\s*$', section, re.MULTILINE)
    return match.group("value") if match else None


def read_bins(text: str) -> list[str]:
    """The `[[bin]]` names a manifest declares."""
    return [name for body in _tables(text, "bin") if (name := _row(body, "name"))]


class Crate:
    """One workspace member's manifest facts the release path reads."""

    def __init__(self, name: str, publishable: bool, version, deps: set[str], dev_deps: set[str]):
        self.name = name
        self.publishable = publishable
        # None inherits the workspace version; a string pins its own.
        self.version = version
        # The deps a published package must find already on the registry.
        self.deps = deps
        # Dev-only deps resolve beside them, but a cycle through one is a
        # publishing deadlock: each side waits for the other on the registry.
        self.dev_deps = dev_deps


def read_crates(root: Path) -> dict[str, Crate]:
    """Every `crates/*` member by name, with the path deps it names."""
    crates: dict[str, Crate] = {}
    for manifest in sorted((root / "crates").glob("*/Cargo.toml")):
        text = manifest.read_text(encoding="utf-8")
        package = _table(text, "package")
        name = _row(package, "name")
        if name is None:
            raise WorkflowError(f"{manifest}: the manifest names no package")
        version = _row(package, "version")
        if version is None and not re.search(r"^version\.workspace\s*=\s*true\s*$", package, re.MULTILINE):
            version = ""
        publishable = not re.search(r"^publish\s*=\s*false\s*$", package, re.MULTILINE)
        deps = _dep_names(text, ("dependencies", "build-dependencies"))
        dev_deps = _dep_names(text, ("dev-dependencies",)) - deps
        crates[name] = Crate(name, publishable, version, deps, dev_deps)
    return crates


# A target-gated table header: the gate spelling up to the last dot, the
# table kind after it (`[target.'cfg(windows)'.dependencies]` and the
# triple-spelling form both carry a `dependencies` kind).
TARGET_TABLE = re.compile(r"^\[target\.(?P<target>[^\]]+)\]\s*$", re.MULTILINE)


def _dep_names(text: str, headers: tuple[str, ...]) -> set[str]:
    """The crate names a manifest's dependency tables spell, the
    target-gated tables of the same kinds included: a row a single
    platform builds still orders the publish and answers the
    publishability check."""
    names = set()
    for match in TARGET_TABLE.finditer(text):
        gate, _, kind = match.group("target").rpartition(".")
        if not gate or kind not in headers:
            continue
        for row in _body(text, match.end()).splitlines():
            row_match = DEP_ROW.match(row.strip())
            if row_match:
                names.add(row_match.group("name"))
    for header in headers:
        for row in _table(text, header).splitlines():
            row_match = DEP_ROW.match(row.strip())
            if row_match:
                names.add(row_match.group("name"))
    return names


def workspace_version(root: Path) -> str | None:
    """The version every member inherits."""
    return _row(_table((root / "Cargo.toml").read_text(encoding="utf-8"), "workspace.package"), "version")


def version_problems(root: Path, crates: dict[str, Crate]) -> tuple[list[str], str | None]:
    """The sources the release reads, cross-checked against the workspace version."""
    problems: list[str] = []
    workspace = workspace_version(root)
    if workspace is None:
        return ["Cargo.toml names no [workspace.package] version"], None
    for name in sorted(crates):
        pinned = crates[name].version
        if pinned and pinned != workspace:
            problems.append(
                f"crates/{name}/Cargo.toml pins version {pinned} instead of inheriting {workspace};"
                f" the release reads one version for the workspace"
            )
        if pinned == "":
            problems.append(f"crates/{name}/Cargo.toml declares no version row at all")
    identity = (root / STD_IDENTITY).read_text(encoding="utf-8")
    row = STD_VERSION_ROW.search(identity)
    if row is None:
        problems.append(f"{STD_IDENTITY} carries no STD_PACKAGE_VERSION row")
    elif row.group("version") != workspace:
        problems.append(
            f"{STD_IDENTITY} states the reserved bundle's version {row.group('version')}, not"
            f" {workspace}; regenerate it from the tagged tree"
        )
    return problems, workspace


def tag_problems(tag: str, workspace: str | None) -> list[str]:
    """The pushed tag must name the version the tree states."""
    if workspace is None:
        return ["no workspace version to compare the tag against"]
    if tag != f"v{workspace}":
        return [f"the tag {tag} does not name the workspace version v{workspace}"]
    return []


def publish_order(crates: dict[str, Crate], edges: dict[str, set[str]]) -> list[str] | None:
    """Every crate once, dependencies first, ties broken by name; None on a cycle."""
    pending = {name: set(deps) for name, deps in edges.items()}
    order: list[str] = []
    while pending:
        ready = sorted(name for name, deps in pending.items() if not deps)
        if not ready:
            return None
        for name in ready:
            del pending[name]
            order.append(name)
        for deps in pending.values():
            deps.difference_update(ready)
    return order


def _graph(crates: dict[str, Crate], dev: bool) -> dict[str, set[str]]:
    """Each member's workspace-internal deps, dev-only edges included on ask."""
    members = set(crates)
    return {
        name: (crate.deps | crate.dev_deps if dev else crate.deps) & members
        for name, crate in crates.items()
    }


def publish_problems(crates: dict[str, Crate]) -> tuple[list[str], list[str] | None, list[str] | None]:
    """The order a crates.io publish would take, and what refuses one.

    `None` for an order means the graph closes a cycle: no publish sequence
    satisfies it, and the second list names the members left unordered.
    """
    problems: list[str] = []
    required = _graph(crates, dev=False)
    order = publish_order(crates, required)
    stuck = None
    if order is None:
        stuck = sorted(name for name, deps in required.items() if deps)
        problems.append(f"the crate graph carries a dependency cycle among {', '.join(stuck)}")
    else:
        whole = _graph(crates, dev=True)
        if publish_order(crates, whole) is None:
            stuck = sorted(name for name, deps in whole.items() if deps)
    for name in sorted(crates):
        if not crates[name].publishable:
            continue
        for dep in sorted((crates[name].deps | crates[name].dev_deps) & crates.keys()):
            if not crates[dep].publishable:
                problems.append(
                    f"crates/{name} is publishable but depends on {dep}, which sets publish = false;"
                    f" a published {name} cannot resolve it"
                )
    return problems, order, stuck


def runner_for(triple: str) -> str | None:
    """The matrix OS a release target triple is built on."""
    for marker, runner in RUNNER_OS:
        if marker in triple:
            return runner
    return None


def release_job(workflow: dict) -> tuple[str, dict] | None:
    """The job driving the release action: the one carrying a `with` block."""
    for name, job in (workflow.get("jobs") or {}).items():
        for step in (job or {}).get("steps") or []:
            if isinstance(step, dict) and "with" in step:
                return name, job
    return None


def workflow_problems(root: Path, workflow: dict, crates: dict[str, Crate]) -> list[str]:
    """The release workflow's contract: trigger, scope, artifact, and guard."""
    problems: list[str] = []
    tags = ((workflow.get("on") or {}).get("push") or {}).get("tags")
    if tags != ["v*"]:
        problems.append(f"the workflow triggers on push tags {tags!r}; a release is a v* tag push")
    scope = (workflow.get("permissions") or {}).get("contents")
    if scope != "write":
        problems.append(f"permissions.contents is {scope!r}; creating a release needs write")

    found = release_job(workflow)
    if found is None:
        return problems + ["the workflow carries no job invoking an action"]
    job_name, job = found
    arguments = next(
        step["with"]
        for step in job["steps"]
        if isinstance(step, dict) and isinstance(step.get("with"), dict)
    )
    runners = ((job.get("strategy") or {}).get("matrix") or {}).get("os") or []

    package = arguments.get("package")
    if package not in crates:
        problems.append(f"the release step packs {package!r}, which is not a workspace member")
    else:
        manifest = (root / "crates" / package / "Cargo.toml").read_text(encoding="utf-8")
        if "ds" not in read_bins(manifest):
            problems.append(f"crates/{package}/Cargo.toml declares no `ds` bin; the archive would carry no binary")
        features = arguments.get("features")
        names = [features] if isinstance(features, str) else list(features or [])
        declared = re.findall(r"^([A-Za-z0-9_-]+)\s*=", _table(manifest, "features"), re.MULTILINE)
        for name in names:
            if name not in declared:
                problems.append(
                    f"crates/{package}/Cargo.toml declares no {name!r} feature; the shipped build keeps its default"
                )

    packed = arguments.get("files_to_pack")
    entries = packed if isinstance(packed, list) else [part for part in (packed or "").split(",") if part.strip()]
    for entry in (entry.strip() for entry in entries):
        if not (root / entry).exists():
            problems.append(f"files_to_pack names {entry}, which is not at the repository root")

    targets = arguments.get("targets")
    triples = targets.split() if isinstance(targets, str) else list(targets or [])
    if not triples:
        problems.append("the release step names no targets")
    for triple in triples:
        runner = runner_for(triple)
        if runner is None:
            problems.append(f"the target {triple} names no runner this workflow can pair it with")
        elif runner not in runners:
            problems.append(f"the target {triple} needs {runner}, which the matrix does not run")
    for runner in sorted({runner for _, runner in RUNNER_OS}):
        if runner not in runners:
            problems.append(f"the matrix omits {runner}; a platform ships no release")

    verifier = (workflow.get("jobs") or {}).get("verify") or {}
    guard = [
        step.get("run")
        for step in verifier.get("steps") or []
        if isinstance(step, dict) and "check_release.py" in (step.get("run") or "")
    ]
    if not guard:
        problems.append("no verify job states the version the tagged tree must carry before the build")
    if "verify" not in (job.get("needs") or []) and job.get("needs") != "verify":
        problems.append(f"the {job_name} job does not wait for the verify job")
    return problems


def extension_problems(root: Path) -> tuple[list[str], str | None]:
    """The extension package's own release facts, parsed without pnpm."""
    problems: list[str] = []
    try:
        package = json.loads((root / EXTENSION).read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as err:
        return [f"{EXTENSION} is not a JSON package: {err}"], None
    version = package.get("version")
    engine = ((package.get("engines") or {}).get("vscode") or "").lstrip("^~>=")
    types = ((package.get("devDependencies") or {}).get("@types/vscode") or "").lstrip("^~>=")
    if engine != types:
        problems.append(
            f"{EXTENSION} targets vscode {engine!r} but types against {types!r};"
            f" packaging refuses a mismatch"
        )
    main = (package.get("main") or "").removeprefix("./")
    ignore = (root / EXTENSION_IGNORE).read_text(encoding="utf-8").splitlines()
    for pattern in (line.strip() for line in ignore if line.strip() and not line.startswith("#")):
        if _excluded(pattern, main):
            problems.append(f"{EXTENSION_IGNORE} excludes {pattern}, the packaged entry point {main}")
    return problems, version


def _excluded(pattern: str, path: str) -> bool:
    """Whether a packaging ignore pattern matches `path` (`**` spans directories)."""
    regex = "".join(
        ".*" if part == "**" else "[^/]*" if part == "*" else re.escape(part)
        for part in re.split(r"(\*\*|\*)", pattern)
    )
    return re.fullmatch(regex, path) is not None


def run(root: Path, tag: str | None = None) -> int:
    """The gate over `root`, checking the pushed tag when one is named."""
    problems: list[str] = []
    crates = read_crates(root)
    if not crates:
        print("check_release: the workspace carries no crates", file=sys.stderr)
        return 1
    faults, workspace = version_problems(root, crates)
    problems += faults
    if tag is not None:
        problems += tag_problems(tag, workspace)
    faults, order, dev_cycle = publish_problems(crates)
    problems += faults
    faults, extension = extension_problems(root)
    problems += faults

    try:
        workflow = parse_workflow((root / WORKFLOW).read_text(encoding="utf-8"))
    except (OSError, WorkflowError) as err:
        problems.append(f"{WORKFLOW} does not parse: {err}")
    else:
        problems += workflow_problems(root, workflow, crates)

    print(f"versions: workspace {workspace}, extension {extension}")
    if order is not None:
        print(f"crates.io order: {', '.join(order)}")
    if dev_cycle is not None:
        print(f"dev-only cycle among {', '.join(dev_cycle)}: no crates.io publish order resolves it")
    for line in problems:
        print(f"check_release: {line}", file=sys.stderr)
    if problems:
        return 1
    print("the release path holds: one version, one artifact, an order a publish admits")
    return 0


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description="Check the release path's invariants without running a release.")
    parser.add_argument(
        "--root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="repository root to read (default: this script's parent)",
    )
    parser.add_argument(
        "--tag",
        help="the pushed tag, which must name the workspace version",
    )
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="run the self-test (tools/test_check_release.py) and exit",
    )
    args = parser.parse_args(argv)
    if args.self_test:
        runpy.run_path(str(Path(__file__).resolve().parent / "test_check_release.py"), run_name="__main__")
        return 0
    return run(args.root.resolve(), args.tag)


if __name__ == "__main__":
    sys.exit(main())
