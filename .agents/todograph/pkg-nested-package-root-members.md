---
id: pkg-nested-package-root-members
description: A path dep vendored inside the root is walked as the root's own members, so one tree answers two package ids and any shared name refuses the compile
status: in_progress
priority: 2
type: decision
tags: [M7, pkg, walk, resolve]
assignee: lane-pkg-boundary
created_at: 2026-12-05T22:50:00Z
updated_at: 2026-12-05T21:55:52.805943074Z
---
Found 2026-12-05 in the r3 pkg-audit lane, probing the vendored-dep shape through the real binary.

`walk_sources` (`crates/ds-pkg/src/dir.rs:200`) admits every `.ds` below the root at every depth; its only boundaries are the root-level `tests/` skip (`dir.rs:238`) and the dot-debris skip, so a directory holding its own `ds.pkg` is no boundary at all. `resolve`'s path arm joins the entry's relative directory without any containment or boundary relation to the declaring root (`crates/ds-pkg/src/resolve.rs:824` in `demands_of`, `resolve.rs:1124` in `Settled::record`), and the manifest's own test blesses the in-root spelling (`crates/ds-pkg/src/manifest.rs:1721,1736` — `[deps.util]` with `path = "vendor/util"`, "the in-root spelling parses"). Nothing refuses the shape and nothing tells the walk that the vendored tree is another package's root, so one tree answers two package ids: the dep's bundle (resolved from its own directory) and the root's member set (walked as `vendor/util/*.ds`).

Repro over a worktree root: `ds.pkg` carries `name = "app"` and `[deps.util]` with `path = "vendor/util"`; `vendor/util/ds.pkg` carries `name = "util"`; `lib.ds` declares `pub fn helper() -> int { 5 }` and `vendor/util/util.ds` declares the same signature. `ds run <root>/main.ds` refuses DS2005 `already defined`, pointing at `vendor/util/util.ds:1:8` redefining `lib.ds:1:8` — a dep the root merely vendors makes the root uncompilable, and the refusal names a path in a package the root does not own. Without a name clash the double compile is silent: editing only `vendor/util/util.ds` re-keys the root's artifact (`DS_RUN_CACHE_DEBUG` answers a different `ir/bytecode/*.dsmod`), because the dep's sources ride the root's member identity, and every face of the walk (compile, `ds test`, `ds save`, `ds info`/`doc`, the dev watch) sees them as root members. `ds save` is unaffected in practice (a path-dep row refuses a save), so the damage is local-run identity and namespace sharing.

Options. (a) The walk stops descending at a nested package root: a directory holding its own `ds.pkg` closes a package boundary, so a vendored tree contributes members only to its own package. One rule in `walk_sources`, all five faces move together, no manifest grammar spent, and a vendored dependency becomes the ordinary layout. (b) Refuse an in-root path dep at parse or resolution (the dep's directory must sit outside the declaring root): the workspace spelling stays the sibling one, but the in-root spelling the grammar test blesses becomes drift and a `vendor/` tree needs a sibling copy instead. (c) Keep the double membership and teach the walk to skip only the dep directories the manifest names: resolution's knowledge inside the walk, so `walk_sources` loses its manifest-free contract, and a dep added after a save changes the member set of an identity already installed.

Recommendation. (a): a package root's member set must be a pure function of the tree, and "a `ds.pkg` closes a package" is the one boundary rule that keeps it so while letting the vendored layout work; the walk already owns an admission boundary (`tests/`, dot names), so this is its third class rather than a new seam. A pin needs a root holding a nested package: the vendored member is not in the root's bundle, the two packages' identities stay distinct, and the DS2005 clash above disappears. Landing: `crates/ds-pkg/src/dir.rs` (the boundary check beside the `tests` skip) plus `crates/ds-pkg/tests/dir.rs` and the `ds save`/`test_cmd` faces.
