---
id: tier2-root-span-serve-comments
description: Stale gate-era comments claim the root door refuses span answers; the union made it serve, and the spawned-child span-entry refusal has no pin
status: done
priority: 2
type: task
tags: [jit, tier2, vm]
assignee: r18spancomments
created_at: 2026-12-13T21:56:29.515312136Z
updated_at: 2026-12-13T22:11:40.50702819Z
done_at: 2026-12-13T22:11:40.50702819Z
---
Found by lane r18audit2, 2026-12-14, against tip 2728cd2ea (should-fix, comment-level only — the pins' invariants hold). The union cc47a9465 retired the root door's facts-width refusal and made word1_root_entry serve the compiled span answer, but three gate-era comments still describe the retired mechanism: crates/ds-cli/tests/tier2_run.rs:238-243 (the once-only pin's doc: the root door "reads the facts row's answer width ... and answers the interpreted dispatch"), and crates/ds-jit/tests/differential.rs:10477-10480 with 10508-10511 (the span_main chain docs: "the entry seam refuses its page ... and the drive runs it interpreted" — those mains drive vm.run, so today the root door serves the span answer through the death boundary). The tests still pass because the serving arm answers tier 1's bytes; only the recorded mechanism is wrong. Second gap riding the same record: the spawned-child entry seam's span refusal (crates/ds-vm/src/vm/word1.rs:576, facts.words > 1) has no dedicated pin — every differential span main enters through the root door, so the entry seam's fall-through face is untested. Accept: the three comments restated to the serving face (the pins' assertions unchanged), and one differential pin driving a span-answering entry through the spawned-child seam answering interpreted once, byte-identical on both tiers.

Landed 2026-12-14 (lane r18spancomments, machine): the three gate-era comments speak the serving face — crates/ds-cli/tests/tier2_run.rs's once-only pin and crates/ds-jit/tests/differential.rs's span_main and whole-chain docs now record the root door serving the compiled span answer through the death boundary, every assertion untouched. The spawned-child entry seam's facts-width refusal gained its dedicated pin, a_spawned_span_answer_entry_refuses_pre_run_and_answers_interpreted_once (crates/ds-jit/tests/differential.rs): a spawned child whose entry folds a loop and answers the two-word span (2n, 5) stays interpreted pre-run — the seam consults the facts row before anything stages or runs, the body printing once, the sampled back edges naming the interpreted run the page never served (the entry-flip contrast pins the served face's empty histogram), and the pair answering identically on both tiers. The refusal is the facts-width face and no other: the descriptor flips compiled and facts.words stands at 2 (the width itself), the staged words fit the scratch, and no Fn slot stages, so the seam's remaining fall-through faces are unreachable by construction.
