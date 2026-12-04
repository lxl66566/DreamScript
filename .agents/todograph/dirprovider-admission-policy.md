---
id: dirprovider-admission-policy
description: "Directory provider admission is unmade: hidden trees walk, an escaping .ds link skips silently, a case-insensitive collision frames an unverifiable identity"
status: open
priority: 2
type: decision
tags: [M7, pkg]
assignee: lane-dirprovider
created_at: 2026-12-04T11:19:42.18896293Z
updated_at: 2026-12-04T11:19:42.18896293Z
---
Audit of `crates/ds-pkg/src/dir.rs` at HEAD (lane dirprovider). The root and member refusal classes landed in the same commit: a root that stats as something other than a directory answers `DirError::NotDirectory`, a root the platform will not stat answers `DirError::Read`, a directory without `ds.pkg` answers `DirError::MissingManifest`, and a member outside UTF-8 answers `DirError::MemberText` naming the member (no bundle frames what no compile reads, so a path dep never keys a store row nothing serves). The remaining calls are admission policy the walk does not decide today.

1. Hidden and ignored trees are walked. The walk admits every `.ds` below the root at every depth, so a `.git/`, `target/`, `.sources/` or nested checkout member joins the bundle and re-keys the package identity under a tree the author does not see as source. Options: skip dot-prefixed directories (the cargo/ripgrep convention, a member `.foo.ds` still admitted or not), or an ignore list in `ds.pkg`. Not decidable from the walk alone: the same walk feeds `ds save`, `ds test`, `ds info` and the dev watch, so a skip moves all five faces together.

2. An escaping or looping `.ds` link is skipped silently. A member authored as `use.ds -> ../shared.ds` (or a self-loop) leaves the member set with no diagnostic, and the compile then refuses an unresolved name far from its cause. The walk answers `Vec<PathBuf>` with no channel for a warning, so the ruling is either refuse the tree naming the link, or widen the walk's answer to carry skipped links beside the members.

3. A case-insensitive member collision. On a case-sensitive worktree `A.ds` and `a.ds` are two distinct members and frame an identity no saved twin can materialize on darwin or windows (a case-insensitive filesystem holds one of them), so the reported identity is unverifiable on those platforms. Options: refuse the build when two member paths fold together case-insensitively, or let the platform-specific saved twin disagree.

4. A member whose file name is not UTF-8 refuses as `BundleError::BadPath` over the lossy spelling (the member path passes through `to_string_lossy`), so the refusal names a replacement-character path no file has. A distinct refusal would name the real file; the disk spelling needs `OsStr` bytes, which the bundle grammar cannot carry.
