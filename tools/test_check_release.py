#!/usr/bin/env python3
"""Self-test for check_release.py. Run directly: python tools/test_check_release.py

Feeds the gate a fabricated repository root — a workspace version inherited by
two crates whose graph the one release step packages, its release workflow, and
the extension package — and asserts what each check refuses: a version row one
source states differently, a tag that names no version in the tree, a workflow
whose trigger, scope, packaged crate, feature, packed files, target pairing, or
version guard left, a workspace without the publish opt-out, a member opting
back into publishing, and an extension package whose engine and battery of
types disagree or whose entry point the packaging excludes. pytest-free, stdlib
only, fast; exits nonzero on the first failed assertion.
"""

from __future__ import annotations

import contextlib
import importlib.util
import io
import json
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location("check_release", HERE / "check_release.py")
cr = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(cr)

VERSION = "1.2.3"

ROOT_MANIFEST = (
    "[workspace]\n"
    'members  = ["crates/*"]\n'
    "\n"
    "[workspace.package]\n"
    f'version      = "{VERSION}"\n'
    'edition      = "2024"\n'
    "publish      = false\n"
)

BINARY_MANIFEST = (
    "[package]\n"
    'name = "one"\n'
    "version.workspace = true\n"
    "publish.workspace = true\n"
    "\n"
    "[[bin]]\n"
    'name = "ds"\n'
    'path = "src/main.rs"\n'
    "\n"
    "[features]\n"
    "shipped = []\n"
)

LIBRARY_MANIFEST = (
    "[package]\n"
    'name = "two"\n'
    "version.workspace = true\n"
    "publish.workspace = true\n"
    "\n"
    "[dependencies]\n"
    'one = { path = "../one" }\n'
)

IDENTITY = (
    "//! generated\n"
    "\n"
    'pub const STD_PACKAGE_VERSION: &str = "' + VERSION + '";\n'
)

WORKFLOW = (
    "name: release\n"
    "\n"
    "on:\n"
    "  push:\n"
    "    tags:\n"
    '      - "v*"\n'
    "\n"
    "permissions:\n"
    "  contents: write\n"
    "\n"
    "jobs:\n"
    "  verify:\n"
    "    runs-on: ubuntu-latest\n"
    "    steps:\n"
    "      - uses: actions/checkout@v7\n"
    '      - run: python3 tools/check_release.py --tag "$GITHUB_REF_NAME"\n'
    "\n"
    "  release:\n"
    "    needs: verify\n"
    "    runs-on: ${{ matrix.os }}\n"
    "    strategy:\n"
    "      matrix:\n"
    "        os: [ubuntu-latest, windows-latest, macos-latest]\n"
    "    steps:\n"
    "      - uses: actions/checkout@v7\n"
    "      - uses: someone/rust-simple-release@main\n"
    "        with:\n"
    "          package: one\n"
    "          files_to_pack: README.md\n"
    "          features: shipped\n"
    "          targets: |\n"
    "            x86_64-unknown-linux-gnu\n"
    "            x86_64-pc-windows-msvc\n"
    "            aarch64-apple-darwin\n"
    "\n"
    "  vsix:\n"
    "    needs: [verify, release]\n"
    "    runs-on: ubuntu-latest\n"
    "    steps:\n"
    "      - uses: actions/checkout@v7\n"
    "      - run: pnpm package\n"
    "        working-directory: editors/vscode\n"
)

EXTENSION = {
    "name": "dreamscript-vscode",
    "version": VERSION,
    "main": "./dist/extension.cjs",
    "engines": {"vscode": "^1.91.0"},
    "devDependencies": {"@types/vscode": "1.91.0"},
}

FILES = {
    "Cargo.toml": ROOT_MANIFEST,
    "README.md": "# the packaged readme\n",
    "crates/one/Cargo.toml": BINARY_MANIFEST,
    "crates/two/Cargo.toml": LIBRARY_MANIFEST,
    "crates/ds-stdlib/src/std_identity.rs": IDENTITY,
    ".github/workflows/release.yml": WORKFLOW,
    "editors/vscode/package.json": json.dumps(EXTENSION, indent=2) + "\n",
    "editors/vscode/.vscodeignore": "src/**\nnode_modules/**\n",
}


def build(root: Path) -> None:
    for rel, text in FILES.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")


def tree(tmp: Path) -> Path:
    root = tmp / "repo"
    build(root)
    return root


def verdict(root: Path, tag: str | None = None) -> int:
    """The gate's exit status over `root`, its report captured."""
    sink = io.StringIO()
    with contextlib.redirect_stdout(sink), contextlib.redirect_stderr(sink):
        return cr.run(root, tag)


def problems(root: Path, tag: str | None = None) -> list[str]:
    """Every line the gate refuses over `root`."""
    captured = io.StringIO()
    sink = io.StringIO()
    with contextlib.redirect_stdout(captured), contextlib.redirect_stderr(sink):
        cr.run(root, tag)
    return [line.split("check_release: ", 1)[1] for line in sink.getvalue().splitlines() if line]


def report(root: Path, tag: str | None = None) -> str:
    """The gate's own normal output over `root`."""
    captured = io.StringIO()
    with contextlib.redirect_stdout(captured), contextlib.redirect_stderr(io.StringIO()):
        cr.run(root, tag)
    return captured.getvalue()


def rewrite(root: Path, rel: str, old: str, new: str) -> None:
    path = root / rel
    text = path.read_text(encoding="utf-8")
    assert old in text, f"{rel} carries no {old!r}"
    path.write_text(text.replace(old, new), encoding="utf-8")


def assert_clean(root: Path, tag: str | None = None) -> None:
    got = problems(root, tag)
    assert got == [], f"a consistent tree refused {got}"
    assert verdict(root, tag) == 0, "a consistent tree passes"


def assert_blames(root: Path, needle: str, tag: str | None = None) -> None:
    got = problems(root, tag)
    assert any(needle in line for line in got), f"no line names {needle!r}: {got}"
    assert verdict(root, tag) == 1, "a refused tree exits nonzero"
    print(f"ok: {needle}")


def test_parse() -> None:
    parsed = cr.parse_workflow(WORKFLOW)
    assert parsed["on"]["push"]["tags"] == ["v*"], parsed
    assert parsed["permissions"] == {"contents": "write"}, parsed
    assert parsed["jobs"]["release"]["needs"] == "verify", parsed
    assert parsed["jobs"]["release"]["strategy"]["matrix"]["os"] == [
        "ubuntu-latest",
        "windows-latest",
        "macos-latest",
    ], parsed
    arguments = parsed["jobs"]["release"]["steps"][1]["with"]
    assert arguments["package"] == "one", arguments
    assert arguments["targets"].split() == [
        "x86_64-unknown-linux-gnu",
        "x86_64-pc-windows-msvc",
        "aarch64-apple-darwin",
    ], arguments
    for broken, why in (
        ("a: b\n  c: d\n", "unexpected indent"),
        ("a:\n  b\n", "expected 'key: value'"),
        ("  a: b\n", "does not start at column 0"),
        ("a:\n\t- b\n", "tab indentation"),
    ):
        try:
            cr.parse_workflow(broken)
        except cr.WorkflowError as err:
            assert why in str(err), (broken, err)
        else:
            raise AssertionError(f"a malformed workflow parsed: {broken!r}")
    print("ok: the workflow parses into nested mappings, lists, and block scalars")


def test_clean(tmp: Path) -> None:
    root = tree(tmp)
    assert_clean(root)
    assert_clean(root, f"v{VERSION}")
    print("ok: a consistent release path passes")


def test_version_sources(tmp: Path) -> None:
    root = tree(tmp)
    rewrite(root, "crates/ds-stdlib/src/std_identity.rs", f'"{VERSION}"', '"9.9.9"')
    assert_blames(root, "std_identity.rs states the reserved bundle's version 9.9.9")
    rewrite(root, "crates/ds-stdlib/src/std_identity.rs", '"9.9.9"', '""')
    assert_blames(root, "carries no STD_PACKAGE_VERSION row")

    root = tree(tmp / "pinned")
    rewrite(root, "crates/two/Cargo.toml", "version.workspace = true", 'version = "9.9.9"')
    assert_blames(root, "crates/two/Cargo.toml pins version 9.9.9")

    root = tree(tmp / "tagged")
    assert_blames(root, "the tag v9.9.9 does not name the workspace version", "v9.9.9")
    print("ok: the version sources agree with each other and with the tag")


def test_workflow_trigger(tmp: Path) -> None:
    root = tree(tmp)
    rewrite(root, ".github/workflows/release.yml", '      - "v*"', '      - "release-*"')
    assert_blames(root, "a release is a v* tag push")

    root = tree(tmp / "scoped")
    rewrite(root, ".github/workflows/release.yml", "contents: write", "contents: read")
    assert_blames(root, "creating a release needs write")
    print("ok: the tag trigger and the release scope are pinned")


def test_workflow_artifact(tmp: Path) -> None:
    root = tree(tmp)
    rewrite(root, ".github/workflows/release.yml", "package: one", "package: three")
    assert_blames(root, "packs 'three', which is not a workspace member")

    root = tree(tmp / "featureless")
    rewrite(root, ".github/workflows/release.yml", "features: shipped", "features: relaxed-slots")
    assert_blames(root, "crates/one/Cargo.toml declares no 'relaxed-slots' feature")

    root = tree(tmp / "packed")
    rewrite(root, ".github/workflows/release.yml", "files_to_pack: README.md", "files_to_pack: README.md,LICENSE")
    assert_blames(root, "files_to_pack names LICENSE, which is not at the repository root")
    print("ok: the packaged crate, its shipped feature, and the packed files are pinned")


def test_workflow_targets(tmp: Path) -> None:
    root = tree(tmp)
    rewrite(root, ".github/workflows/release.yml", "os: [ubuntu-latest, windows-latest, macos-latest]", "os: [windows-latest, macos-latest]")
    assert_blames(root, "x86_64-unknown-linux-gnu needs ubuntu-latest, which the matrix does not run")
    assert_blames(root, "the matrix omits ubuntu-latest; a platform ships no release")

    root = tree(tmp / "runnerless")
    rewrite(root, ".github/workflows/release.yml", "os: [ubuntu-latest, windows-latest, macos-latest]", "os: [ubuntu-latest]")
    assert_blames(root, "the matrix omits windows-latest; a platform ships no release")

    root = tree(tmp / "unpaired")
    rewrite(root, ".github/workflows/release.yml", "x86_64-pc-windows-msvc", "x86_64-unknown-freebsd")
    assert_blames(root, "the target x86_64-unknown-freebsd names no runner this workflow can pair it with")
    print("ok: every target is paired with a runner its matrix carries")


def test_workflow_guard(tmp: Path) -> None:
    root = tree(tmp)
    rewrite(root, ".github/workflows/release.yml", 'check_release.py --tag "$GITHUB_REF_NAME"', "echo verified")
    assert_blames(root, "no verify job states the version the tagged tree must carry")

    root = tree(tmp / "unwaited")
    rewrite(root, ".github/workflows/release.yml", "    needs: verify\n", "")
    assert_blames(root, "the release job does not wait for the verify job")

    root = tree(tmp / "unparseable")
    rewrite(root, ".github/workflows/release.yml", "jobs:\n", "jobs\n")
    assert_blames(root, "release.yml does not parse")
    print("ok: the version guard runs ahead of the matrix")


def test_publish_policy(tmp: Path) -> None:
    root = tree(tmp)
    crates = cr.read_crates(root)
    assert crates["one"].publishable is False, crates
    assert crates["two"].publishable is False, crates
    problems, publishable = cr.publish_problems(crates, cr.workspace_publish_off(root))
    assert problems == [], problems
    assert publishable == [], publishable

    # A member opting back in is the refusal the policy names, in either
    # cargo spelling: `true`, or a registry list.
    root = tree(tmp / "optin")
    rewrite(root, "crates/two/Cargo.toml", "publish.workspace = true", "publish = true")
    problems, publishable = cr.publish_problems(cr.read_crates(root), cr.workspace_publish_off(root))
    assert publishable == ["two"], publishable
    assert any("crates/two/Cargo.toml opts back into crates.io publishing" in line for line in problems), problems

    root = tree(tmp / "registry")
    rewrite(root, "crates/two/Cargo.toml", "publish.workspace = true", 'publish = ["crates-io", "other"]')
    problems, publishable = cr.publish_problems(cr.read_crates(root), cr.workspace_publish_off(root))
    assert publishable == ["two"], publishable
    assert any("crates/two/Cargo.toml opts back into crates.io publishing" in line for line in problems), problems

    # A member's own `publish = false` stays unpublishable beside the policy.
    root = tree(tmp / "ownoff")
    rewrite(root, "crates/two/Cargo.toml", "publish.workspace = true", "publish = false")
    problems, publishable = cr.publish_problems(cr.read_crates(root), cr.workspace_publish_off(root))
    assert problems == [], problems
    assert publishable == [], publishable

    # The workspace opt-out row itself is the gate: without it the
    # inheriting members answer publishable and every one refuses.
    root = tree(tmp / "nopolicy")
    rewrite(root, "Cargo.toml", "publish      = false\n", "")
    problems, publishable = cr.publish_problems(cr.read_crates(root), cr.workspace_publish_off(root))
    assert publishable == ["one", "two"], publishable
    assert any("carries no [workspace.package] publish = false" in line for line in problems), problems
    assert any("crates/one/Cargo.toml opts back into" in line for line in problems), problems
    assert any("crates/two/Cargo.toml opts back into" in line for line in problems), problems

    # The member set follows the workspace's own `members` row: a member
    # outside crates/ is read and its opt-in named.
    root = tree(tmp / "elsewhere")
    rewrite(root, "Cargo.toml", 'members  = ["crates/*"]', 'members  = ["crates/*", "tools/helper"]')
    helper = root / "tools/helper"
    helper.mkdir(parents=True)
    (helper / "Cargo.toml").write_text(
        '[package]\nname = "three"\nversion.workspace = true\npublish = ["crates-io"]\n', encoding="utf-8"
    )
    problems, publishable = cr.publish_problems(cr.read_crates(root), cr.workspace_publish_off(root))
    assert publishable == ["three"], publishable
    assert any("tools/helper/Cargo.toml opts back into" in line for line in problems), problems
    print("ok: the publish policy answers zero publishable members and names every opt-in")


def test_extension(tmp: Path) -> None:
    root = tree(tmp)
    package = root / "editors/vscode/package.json"
    package.write_text("{not json", encoding="utf-8")
    assert_blames(root, "is not a JSON package")

    root = tree(tmp / "engine")
    rewrite(root, "editors/vscode/package.json", '"@types/vscode": "1.91.0"', '"@types/vscode": "1.80.0"')
    assert_blames(root, "targets vscode '1.91.0' but types against '1.80.0'")

    root = tree(tmp / "ignored")
    rewrite(root, "editors/vscode/.vscodeignore", "src/**", "src/**\ndist/**")
    assert_blames(root, "excludes dist/**, the packaged entry point dist/extension.cjs")
    print("ok: the extension package's engine, types, and entry point agree")


def test_vsix_channel(tmp: Path) -> None:
    root = tree(tmp)
    path = root / ".github/workflows/release.yml"
    text = path.read_text(encoding="utf-8")
    path.write_text(text[: text.index("\n  vsix:")], encoding="utf-8")
    assert_blames(root, "no vsix job running pnpm package")

    root = tree(tmp / "offversion")
    rewrite(root, "editors/vscode/package.json", '"' + VERSION + '"', '"0.1.0"')
    assert_blames(root, "the workspace's " + VERSION)
    print("ok: the vsix rides the release and tracks the workspace version")


def test_repository(tmp: Path) -> None:
    # The gate over its own input: the workspace and the workflow it ships.
    root = HERE.parent
    crates = cr.read_crates(root)
    assert crates, "the workspace carries no crates"
    workspace = cr.workspace_version(root)
    assert workspace is not None, "the workspace states no version"
    assert cr.tag_problems(f"v{workspace}", workspace) == []
    assert_clean(root, f"v{workspace}")
    printed = report(root, f"v{workspace}")
    assert "publishable members: 0" in printed, printed
    for path in sorted((root / ".github/workflows").glob("*.yml")):
        cr.parse_workflow(path.read_text(encoding="utf-8"))
    tools = cr.parse_workflow((root / ".github/workflows/ci.yml").read_text(encoding="utf-8"))["jobs"]["tools"]["steps"]
    runs = [step.get("run") for step in tools if isinstance(step, dict)]
    assert "python3 tools/check_release.py --self-test" in runs, runs
    assert "python3 tools/check_release.py" in runs, runs
    print("ok: every workflow file parses and CI runs the gate")


def main() -> int:
    test_parse()
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        for case in (
            test_clean,
            test_version_sources,
            test_workflow_trigger,
            test_workflow_artifact,
            test_workflow_targets,
            test_workflow_guard,
            test_publish_policy,
            test_extension,
            test_vsix_channel,
        ):
            case(base / case.__name__)
            base.joinpath(case.__name__).mkdir(parents=True, exist_ok=True)
        test_repository(base / "repository")
    print("the release path gate answers every case")
    return 0


if __name__ == "__main__":
    sys.exit(main())
