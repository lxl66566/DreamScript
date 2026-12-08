---
id: fix-lower-probes-tag-none-reserved
description: 48 ds-lower e2e pins fail on clean main HEAD with DS2022 tag none reserved; the probes must stop claiming the predeclared atom
status: done
priority: 2
type: task
tags: [lower, tests]
assignee: lane-fixtures
created_at: 2026-12-07T21:04:32.219192342Z
updated_at: 2026-12-07T21:28:49.486273904Z
done_at: 2026-12-07T21:28:49.486273904Z
---
Found while landing probe-container-union-ctor-refusal (lane-ctor, 2026-12-08). The `none` unit-atom reservation (DS2022, "a tag cannot claim the name") landed on main and 48 ds-lower e2e probes still declare `tag none` in their probe sources; `cargo nextest run -p ds-lower` on clean main HEAD (00f35f1a, verified with the lane's changes stashed) fails 48 tests across 15 suites:

span_channel_e2e (15), multi_atom_uses_e2e (6), arena_e2e (5), ref_e2e (4), shape_instantiation_e2e (3), arena_graph_e2e (3), shift_bitwise_e2e (2), pure_builtin_e2e (2), fuzz_exec_gen (2), span_fields_e2e (1), ret_refusal_span (1), generic_struct_values_e2e (1), generic_enum_values_e2e (1), fuzz_run_diff (1), combinators_e2e (1).

Every checked failure answers `error[DS2022]: none is the predeclared unit atom; a tag cannot claim the name` at the probe's own `tag none` line; the fuzz suites panic on the same refusal. Fix: rewrite the probes to drop the `tag none` declaration (the predeclared atom already answers `none` spellings in unions and optionals) and restore `cargo nextest run -p ds-lower` green.

- Landed 466304be (lane-fixtures, 2026-12-08). All 48 probes are clean of the reserved spelling; `cargo nextest run -p ds-lower -j 4 --no-fail-fast` answers 1070 pass / 1 documented fail.
- The repair split two shapes. Standalone union probes renamed the sentinel mechanically and stay green: multi_atom_uses_e2e + arena_graph_e2e + ref_e2e + ret_refusal_span + span_fields_e2e + generic_struct_values_e2e (+benches/lower.rs) to `opt`; generic_enum_values_e2e and two shape_instantiation_e2e blocks to `miss` (those files already own an `opt` identifier); shift_bitwise_probe.ds to `opt`. Probes that read a container answer or feed the extraction family dropped the declaration and spell the predeclared atom instead: span_channel_e2e's ambient, combinators_e2e's wider-answer probe, pure_builtin_probe.ds, shape_instantiation_e2e's element-seams block, and both fuzz/exec_gen.rs vocabularies (lib module + ambient).
- Contract fact the DS2022 gate was masking: the lowering's checked-read door and the @std extraction family answer only the predeclared `none` as the absence member. A synthetic absence tag in a checked-read union refuses at lowering (`Unsupported: a checked read's none member is outside the M3 runtime contract`), and `unwrap_or` over `t | <synthetic>` refuses DS2001. So container ok/none probes must keep the `none` spelling; only standalone unions can carry a synthetic sentinel.
- Residual (another lane's card): arena_e2e `the_at_answer_reads_as_a_value_and_a_mutation_lands_on_its_copy` fails at the same checked-read door (arena_e2e.rs:50, `t | opt` answer union renamed by 22c7d7f5 feeding `arena_at`) — belongs to probe-union-elem-get-trap (lane-unionread). Evidence for that lane: re-spelling that answer union to the predeclared `none` clears the door face; the deeper union-element indexed-get trap the card repros is untouched by this.
