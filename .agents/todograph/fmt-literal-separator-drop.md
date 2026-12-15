---
id: fmt-literal-separator-drop
description: ds fmt strips integer digit separators (1_000_000 prints 1000000) while radix prefixes and width suffixes survive; the tutorial teaches separators
status: open
priority: 3
type: task
tags: [fmt, tutorial, audit]
assignee: r19fmt
created_at: 2026-12-14T21:05:03.460907384Z
updated_at: 2026-12-14T21:05:03.460907384Z
---
Found on lane r19fmt's tutorial fence audit (2026-12-15, machine-made, against 413f3b141): `ds fmt` rewrites `sleep(10_000_000)` to `sleep(1000000)` (tutorial concurrency fence) and `const a = 1_000_000` to `const a = 1000000`, while `0xff`, `0b1010`, `0o777`, `42u32`, `2.0f32` keep their spelling. The tutorial (docs/en/tutorial.md, "Values and bindings") teaches "literals take separators and radix prefixes (`1_000_000`, ...)" and the parse suite pins separator spellings as accepted positives, so the one literal face the formatter erases is the one the prose names first. Value-preserving, so a taste call rather than a bug: rustfmt keeps `1_000_000`; python's formatter drops the separator the source wrote.

Accept: decide the formatter's number-printer contract and pin it. Either the printer regroups decimal digits (3s, rustfmt-style) so the tutorial's spelling is fmt-stable, or the drop stays and the tutorial's values paragraph notes that fmt prints the bare digits. Evidence: `ds fmt` over `const a = 1_000_000\nconst b = 0xff\n...` in the audit scratch.
