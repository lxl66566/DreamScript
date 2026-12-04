---
id: pkg-dep-path-rooted-spelling
description: The dep path grammar admits a rooted Windows spelling, so one manifest's path dep resolves two different directories per host
status: open
priority: 2
type: decision
tags: [M7, pkg]
assignee: lane-pkgfinal
created_at: 2026-12-04T16:32:05.657514209Z
updated_at: 2026-12-04T16:32:05.657514209Z
---
`valid_dep_path` (`crates/ds-pkg/src/manifest.rs`) documents a relative directory: printable ASCII, no backslash, no leading or trailing separator, no empty or `.` segment, `..` allowed for a sibling spelling. It does not refuse a segment carrying a drive letter, so `path = "C:/shared/lib"` parses. On the unixes that value is a relative directory inside the declaring root; on Windows a drive-prefixed path is rooted, and `Path::join` replaces the base, so the same manifest resolves an absolute directory the declaring root does not own.

The resolution joins live in `crates/ds-pkg/src/resolve.rs`: `demands_of`'s path arm (`canonicalize_bare(&base.join(path))`) and `Settled::record`'s own join (`base.join(path)`). Both inherit the platform's join rule, so the two hosts disagree about which package a manifest names, and the Windows spelling reads outside the workspace with no refusal.

Options: (a) tighten the grammar to refuse a colon in any path segment (a manifest-format change; a legitimate unix directory name carrying `:` becomes unspellable); (b) refuse at resolution when the joined path is not below the declaring base, naming the entry (leaves the grammar as it is and keeps `..` spellings that stay inside the workspace, at the cost of refusing a sibling outside it); (c) refuse only a path whose spelling `is_absolute` under the host, so the Windows drive form refuses while the unix one keeps its meaning (the least surface, but one manifest still spells two different relative directories per host).

Repro: `valid_dep_path("C:/shared/lib")` is true at HEAD; on Windows the resolution's join answers `C:/shared/lib`, on Linux `<root>/C:/shared/lib`.