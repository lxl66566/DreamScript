---
id: dirprovider-admission-policy
description: "Directory provider admission is unmade: hidden trees walk, an escaping .ds link skips silently, a case-insensitive collision frames an unverifiable identity"
status: done
priority: 2
type: decision
tags: [M7, pkg]
assignee: lane-r1-pkg
created_at: 2026-12-04T11:19:42.18896293Z
updated_at: 2026-12-04T21:49:46.97499707Z
done_at: 2026-12-04T21:49:46.97499707Z
---
Audit of `crates/ds-pkg/src/dir.rs` at HEAD (lane dirprovider). The root and member refusal classes landed in the same commit: a root that stats as something other than a directory answers `DirError::NotDirectory`, a root the platform will not stat answers `DirError::Read`, a directory without `ds.pkg` answers `DirError::MissingManifest`, and a member outside UTF-8 answers `DirError::MemberText` naming the member (no bundle frames what no compile reads, so a path dep never keys a store row nothing serves). The remaining calls are admission policy the walk does not decide today.

1. Hidden and ignored trees are walked. The walk admits every `.ds` below the root at every depth, so a `.git/`, `target/`, `.sources/` or nested checkout member joins the bundle and re-keys the package identity under a tree the author does not see as source. Options: skip dot-prefixed directories (the cargo/ripgrep convention, a member `.foo.ds` still admitted or not), or an ignore list in `ds.pkg`. Not decidable from the walk alone: the same walk feeds `ds save`, `ds test`, `ds info` and the dev watch, so a skip moves all five faces together.

2. An escaping or looping `.ds` link is skipped silently. A member authored as `use.ds -> ../shared.ds` (or a self-loop) leaves the member set with no diagnostic, and the compile then refuses an unresolved name far from its cause. The walk answers `Vec<PathBuf>` with no channel for a warning, so the ruling is either refuse the tree naming the link, or widen the walk's answer to carry skipped links beside the members.

3. A case-insensitive member collision. On a case-sensitive worktree `A.ds` and `a.ds` are two distinct members and frame an identity no saved twin can materialize on darwin or windows (a case-insensitive filesystem holds one of them), so the reported identity is unverifiable on those platforms. Options: refuse the build when two member paths fold together case-insensitively, or let the platform-specific saved twin disagree.

4. A member whose file name is not UTF-8 refuses as `BundleError::BadPath` over the lossy spelling (the member path passes through `to_string_lossy`), so the refusal names a replacement-character path no file has. A distinct refusal would name the real file; the disk spelling needs `OsStr` bytes, which the bundle grammar cannot carry.

## Investigated (2026-12-05, lane-r1-sweep2)

Ground truth. The walk (`crates/ds-pkg/src/dir.rs:152`) admits every entry below the root at every depth; the only skip is the root-level `tests` directory (dir.rs:180), so `.git/`, `target/`, `.sources/` and nested checkouts contribute members. A `.ds` link whose canonical target is not a file inside the root is dropped at dir.rs:189 with no channel — the walk answers `Vec<PathBuf>` and `link_resolves_inside` (dir.rs:199) folds escape and loop into one silent `continue`. Members key by lossy relative path (dir.rs:265) with no case-fold check, so `A.ds`/`a.ds` frame an identity a case-insensitive twin cannot materialize. A non-UTF-8 OS name passes `to_string_lossy` (dir.rs:265) and refuses as `BundleError::BadPath` over the replacement-character spelling (`crates/ds-pkg/src/package.rs:58`). The same walk feeds the compile faces (`crates/ds-cli/src/package.rs:483`, 861), `ds save` (`crates/ds-cli/src/save.rs:232`) and the dev watch (`crates/ds-cli/src/dev.rs:820`), so any skip moves all faces at this one seam.

Options. (1) Skip dot-prefixed names in the walk versus an ignore list in `ds.pkg`. (2) Refuse the tree naming the link versus widening the walk's answer to carry skipped links beside the members. (3) Refuse a case-folded member collision versus letting the platform twin disagree. (4) A distinct refusal naming the real OS file versus the lossy `BadPath`.

Recommendation. (1) Skip dot-prefixed names in the walk — it is the convention the author's tools already carry, fixes all five faces at one seam, and spends no manifest grammar; an ignore list is new declarative surface with matching semantics no measured need backs. Landing: `crates/ds-pkg/src/dir.rs`. (2) Refuse the tree naming the link — a source the author wrote but the package silently drops moves the failure to an unresolved name far from the cause, and a struct-carrying answer makes all five consumers thread a warning channel; the refusal is local and needs no new surface. Landing: `crates/ds-pkg/src/dir.rs` (a `DirError` variant naming the link). (3) Refuse the case-folded collision — the bundle identity's contract is that any platform can materialize the content it names, and an unverifiable identity poisons the store's content-addressing, not just portability politeness. Landing: `crates/ds-pkg/src/dir.rs` (one fold over the keyed members). (4) Refuse naming the real file — `DirError` already carries `PathBuf` (dir.rs:72), the bundle grammar stays ASCII (no `OsStr` in the framing), and the message a user can act on is the honest one. Landing: `crates/ds-pkg/src/dir.rs`.

## Ruled (2026-12-05, machine, coordinator)

The shared walk skips dot-prefixed names, refuses the tree naming an escaping or looping link instead of continuing silently, refuses case-folded member collisions as an unmaterializable identity, and answers a distinct refusal carrying the real OS path. All five faces move together through the one walk seam.
## Landed (2026-12-05, lane-r1-pkg)

All four admission classes landed in the shared walk on lane/r1-pkg. `walk_sources` skips dot-prefixed names at every depth; a `.ds` link whose canonical target is not a file inside the root refuses the tree as `DirError::UnresolvedLink` naming the link and the root (no more silent drop); two members whose paths fold together case-insensitively refuse as `DirError::CaseCollision` carrying the ascending-first bundle-relative member spellings (the deterministic pair); a member whose OS path does not spell in UTF-8 refuses as `DirError::MemberName` naming the real file instead of the lossy `BadPath` spelling. The five faces (compile, test, save, info, doc, and the dev watch's member walk) move together through the one seam. The `ds save` escaping-link pin moved from the silent-skip shape to the refusal shape. Pins: four in `crates/ds-pkg/tests/dir.rs` (one per admission class, case-folding and link-privilege skips where the platform cannot stage the tree) and `the_faces_answer_the_walk_s_admission_together` (one colliding tree refuses save/info/doc/run/test with the same answer; the clean twin answers each). Suites: ds-pkg 126 passed, ds-cli save 12 passed, info/test_cmd/build_identity_watch 27 passed.
