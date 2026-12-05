---
id: pkg-dep-path-rooted-spelling
description: The dep path grammar admits a rooted Windows spelling, so one manifest's path dep resolves two different directories per host
status: done
priority: 2
type: decision
tags: [M7, pkg]
assignee: lane-pkgfinal
created_at: 2026-12-04T16:32:05.657514209Z
updated_at: 2026-12-04T20:59:35.054226799Z
done_at: 2026-12-04T20:59:35.054226799Z
---
`valid_dep_path` (`crates/ds-pkg/src/manifest.rs`) documents a relative directory: printable ASCII, no backslash, no leading or trailing separator, no empty or `.` segment, `..` allowed for a sibling spelling. It does not refuse a segment carrying a drive letter, so `path = "C:/shared/lib"` parses. On the unixes that value is a relative directory inside the declaring root; on Windows a drive-prefixed path is rooted, and `Path::join` replaces the base, so the same manifest resolves an absolute directory the declaring root does not own.

The resolution joins live in `crates/ds-pkg/src/resolve.rs`: `demands_of`'s path arm (`canonicalize_bare(&base.join(path))`) and `Settled::record`'s own join (`base.join(path)`). Both inherit the platform's join rule, so the two hosts disagree about which package a manifest names, and the Windows spelling reads outside the workspace with no refusal.

Options: (a) tighten the grammar to refuse a colon in any path segment (a manifest-format change; a legitimate unix directory name carrying `:` becomes unspellable); (b) refuse at resolution when the joined path is not below the declaring base, naming the entry (leaves the grammar as it is and keeps `..` spellings that stay inside the workspace, at the cost of refusing a sibling outside it); (c) refuse only a path whose spelling `is_absolute` under the host, so the Windows drive form refuses while the unix one keeps its meaning (the least surface, but one manifest still spells two different relative directories per host).

Repro: `valid_dep_path("C:/shared/lib")` is true at HEAD; on Windows the resolution's join answers `C:/shared/lib`, on Linux `<root>/C:/shared/lib`.## Investigated (2026-12-05, lane-r1-sweep)

**Ground truth.** `valid_dep_path` (crates/ds-pkg/src/manifest.rs:87-95) admits any printable-ASCII, backslash-free, non-slash-leading spelling whose segments are non-empty and not `.`; there is no colon check, so `path = "C:/shared/lib"` parses. Both joins inherit the host join rule: the load walk's path arm at crates/ds-pkg/src/resolve.rs:824 (`canonicalize_bare(&base.join(path))`, inside `demands_of`) and the settled pass's row arm at resolve.rs:1124-1125. `canonicalize_bare` (crates/ds-pkg/src/dir.rs:38-40) keeps the lexical spelling when the platform cannot resolve, so unix reads `<root>/C:/shared/lib` while Windows `Path::join` replaces the base and reads outside the declaring root. Note the deliberately admitted `..` sibling spelling is load-bearing: the `save-path-dep-unservable` repro manifests pin `path = "../foo"`, which resolves outside the declaring root by design.

**Options.**
(a) Refuse a colon in any segment at parse time: the manifest grammar stays host-neutral and the drive-prefix family becomes unspellable everywhere. Loss: a unix directory named with `:` loses its dep-path spelling — marginal, since `:` cannot appear in a Windows directory name, so no cross-platform package can carry one regardless.
(b) Containment check at resolution (the joined path must stay below the declaring base): refuses the sanctioned `..` sibling spelling — the repro manifests above pin exactly that shape — and distinguishing siblings from escapes would need a workspace-root concept resolution does not hold.
(c) Refuse only when the spelling is absolute under the host: the refusal itself becomes host-dependent, so one manifest still means two different directories per host — the divergence the card names, with the validity inverted.

**Recommendation.** Option (a): the manifest is portable content and its grammar must not consult the host, so parse-time refusal of the drive-prefix family is the only option under which one spelling names one directory on every host, and the colon is no real loss for the same reason. Cost to land: one byte filter in crates/ds-pkg/src/manifest.rs:89 (`b != b':'`), the doc comment at :87 updated, the refusal naming the offending segment, plus manifest test rows; resolve.rs untouched.

## Ruled (2026-12-05, machine, coordinator)

Option (a): the dep path grammar refuses a colon in any path segment at parse time. Rooted Windows spellings leave the grammar, the .. sibling spelling stays sanctioned.