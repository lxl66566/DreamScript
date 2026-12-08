---
id: none-spelling-cross-file-shadow
description: A foreign private def named none steals the universe spelling in every other file, flooding ambient t | none unions, none values, and is none tests
status: in_progress
priority: 2
type: task
tags: [check, diag]
assignee: lane-nonevis
created_at: 2026-12-07T20:40:54.182941474Z
updated_at: 2026-12-07T20:54:07.527926226Z
---
Found 2026-12-08 by lane-headname while fixing ambient-headname-binder-leak; verified pre-existing on main's 2026-12-07 binary. Repro: a user file 'struct none { x: int }' (or 'enum none { x }') under the ambient floods the report with DS4017 at every ambient t | none row, none value, and is none test (std/ambient.ds rows 322..3102, dozens of diagnostics), plus downstream DS2001 (unwrap_or receiver no longer optional) and DS2002 (none is a type, not a value) — the user's private def claims the shared namespace ahead of the universe sentinel in type_name_use's def-first ordering, and the sentinel reads (package.declares("none") in resolve arm_tag's BuiltinNone gate and the checker's unit_pattern_atom) span foreign files too, so even arm labels named none lose their universe reading. Principle: the universe spelling none is per-file vocabulary; another file's private def named none must never claim it. Direction: resolve none in explicit positions through the reading file's own namespace first (the sentinel answers the universe atom unless THIS file declares none), mirroring the vis_serves gate the head-arm override landed.