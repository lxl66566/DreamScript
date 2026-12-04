---
id: check-comptime-tables-struct
description: expand_comptime_instances takes 8 &mut output tables; group them into one struct the comptime-expansion loop owns
status: done
priority: 3
type: task
tags: [M6, M2, refactor]
created_at: 2026-12-03T20:22:53.747605193Z
updated_at: 2026-12-03T21:50:52.058298674Z
---
Verified 2026-12-04 (lane front-review): crates/ds-check/src/type_of/mod.rs:1404 threads a bag of &mut FxHashMap outputs through every caller; the crate already owns the context-struct pattern (Bodies). Signature and plumbing shrink; behavior-preserving.

## Landed (2026-12-04, lane compstruct)

The six &mut tables expand_comptime_instances threaded (comptime_loops, comptime_sites, instance_records, instance_loops, nested_loops, self_fns) grouped into InstanceTables in type_of/mod.rs, following the Bodies context-struct pattern. The signature went from 12 params to 7; analyze assembles the bundle at the expansion call and lifts the real tables back out into Checked by field, the site table still dying with the analysis. Behavior-preserving: ds-check 588 tests green, clippy -D warnings clean over ds-check + ds-comptime.
