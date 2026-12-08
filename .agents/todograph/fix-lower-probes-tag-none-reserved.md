---
id: fix-lower-probes-tag-none-reserved
description: 48 ds-lower e2e pins fail on clean main HEAD with DS2022 tag none reserved; the probes must stop claiming the predeclared atom
status: in_progress
priority: 2
type: task
tags: [lower, tests]
assignee: lane-fixtures
created_at: 2026-12-07T21:04:32.219192342Z
updated_at: 2026-12-07T21:07:35.36841484Z
---
Found while landing probe-container-union-ctor-refusal (lane-ctor, 2026-12-08). The `none` unit-atom reservation (DS2022, "a tag cannot claim the name") landed on main and 48 ds-lower e2e probes still declare `tag none` in their probe sources; `cargo nextest run -p ds-lower` on clean main HEAD (00f35f1a, verified with the lane's changes stashed) fails 48 tests across 15 suites:

span_channel_e2e (15), multi_atom_uses_e2e (6), arena_e2e (5), ref_e2e (4), shape_instantiation_e2e (3), arena_graph_e2e (3), shift_bitwise_e2e (2), pure_builtin_e2e (2), fuzz_exec_gen (2), span_fields_e2e (1), ret_refusal_span (1), generic_struct_values_e2e (1), generic_enum_values_e2e (1), fuzz_run_diff (1), combinators_e2e (1).

Every checked failure answers `error[DS2022]: none is the predeclared unit atom; a tag cannot claim the name` at the probe's own `tag none` line; the fuzz suites panic on the same refusal. Fix: rewrite the probes to drop the `tag none` declaration (the predeclared atom already answers `none` spellings in unions and optionals) and restore `cargo nextest run -p ds-lower` green.
