---
id: vm-tier2-docs-stale
description: ds-vm's tier-2 doc comments still state that no tier-2 code exists and that the word-1 writer has not landed
status: done
priority: 3
type: task
tags: [M8, jit, docs]
created_at: 2026-12-05T23:22:00.000000000Z
updated_at: 2026-12-05T23:59:00.000000000Z
done_at: 2026-12-05T23:59:00.000000000Z
---
Two doc comments state the pre-writer tree as current: `crates/ds-vm/src/lib.rs`:53 says the stored lowering is "consumed by nothing until the word-1 writer lands", and `crates/ds-vm/src/vm.rs`:975-976 says "Tier-1 behavior is byte-identical in both states today: no tier-2 code exists, and the entry descriptor's word-1 flip stays uncalled until its writer lands". The writer landed 2026-12-04: `crates/ds-vm/src/loader.rs`:446-476 lowers each installed version behind the switch and calls `ds_jit::word1::compile_module`, answering the per-function bodies `.with_word1` stores, and the switch's own pins cover the flip (`crates/ds-vm/tests/tier_switch.rs`:307 `the_word1_flip_lands_once_and_answers_tier1`, `:373` `the_switch_off_install_never_flips`). The lowering field's own doc is correct (`crates/ds-vm/src/module.rs`:232-238: read by the writer, consumed by nothing in tier 1), so the fix is the two comments above.

Landed 2026-12-05 (`crates/ds-vm/src/lib.rs`'s entries bullet, `crates/ds-vm/src/vm.rs`'s `tier2` field and `enable_tier2` docs): each describes the load-time lowering, the writer compiling it callees-before-callers, the descriptor flips it performs, and the refused-function degradation, with no pre-writer wording. The `tier2` field's own doc also claimed the pin-bake job and a forced-tier selector share the switch; it now names the differential harness's tier-pair legs as the only reader and records that the pin-bake kernels run tier 1. `docs/en/design-decisions.md`'s H1.5 invariant carried the same false sentence and now records the measured fact under card `pin-bake-tier-switch`.
