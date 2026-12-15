---
id: derive-ambient-harness-lag
description: "The ambient cannot carry #[derive] until ~12 raw-tree lower harnesses route through the meta expansion the real pipeline always runs"
status: done
priority: 3
type: task
tags: [stdlib, harness]
assignee: r15derive
created_at: 2026-12-11T04:41:55.342598003Z
updated_at: 2026-12-12T20:17:32.356715324Z
done_at: 2026-12-12T20:17:32.356715324Z
---
Measured on lane-stdfurn (2026-12-11, tree 783f7194) while ruling the net_err show face: the ambient cannot carry a `#[derive]` attribute today without redding every raw-tree lower harness, because ~12 harnesses parse AMBIENT_SOURCE fresh and lower without the meta layer's derive expansion, while the real pipeline (ds-cli source.rs's compile_text, the ambient blob's own gen) always expands first. Two distinct harness bugs surfaced: (1) raw-tree lowers refuse the attribute outright ("a derive attribute is outside the M3 runtime contract", member_walker/prng_e2e shape); (2) mint_determinism's parse-then-mark-preexpanded shortcut trips the debug assert "a pre-expanded tree carries no expansion work". The honest fix per the run path: route raw-tree harnesses through ds_meta::analyze_owned (no marks) and lower over analyzed.asts, and serve the ambient from ds_stdlib::ambient_ast where the harness claims to mirror the blob discipline. No urgency — the ambient simply cannot use derives until the sweep lands, and the two furniture faces this round landed as hand impls instead. Files: crates/ds-stdlib/tests/{member_walker,mint_determinism,prng_e2e}.rs, crates/ds-pins/src/kernel_chain.rs + benches/{ref_deref,reentry_kernel,arena_bypass}.rs + examples/opcode_census.rs, crates/ds-lower/tests/{template_section,string_walk_mutation_e2e,str_show_e2e,span_section_e2e,derive_show_cover_e2e,ord_pick_e2e,optional_word_union_e2e}.rs, crates/ds-cli/tests/{relocation_gate,nursery_exit_hooks}.rs.
