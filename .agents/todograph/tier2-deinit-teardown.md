---
id: tier2-deinit-teardown
description: "Deinit hooks drop under compiled pages: kept-frame teardown fires lost at the drain, capture hooks defer to process exit; contract must match tier 1"
status: done
priority: 1
type: task
tags: [jit, tier2, memory]
assignee: r18deinit
created_at: 2026-12-13T20:28:38.69190421Z
updated_at: 2026-12-14T20:17:58.50595955Z
done_at: 2026-12-14T20:17:58.50595955Z
---
Class C of corpus-tier-pair-gate findings (2026-12-14). Fix the kept-frame census under compiled pages so the teardown drain and the frame-death path fire the same hooks in the same order as tier 1; loud Refused only for shapes a page cannot carry. Land tier-pair pins for teardown_deinit and closure_capture_hooks.
## Entries

2026-12-14 (lane r18deinit, machine, against 99c03506): both faces fixed, no refusal needed — the drain walk serves pages. Machine ruling: the deinit contract holds identically on both tiers. The fires boundary set is the interpreter's own (the OP_CALL arm's drain and the return boundary's, both skipped under the teardown drive flag), and pages carry it whole: the fires door pastes before every covered call site (plain call, guarded self-call, native and platform call-outs — the generic, callable, and span-store sites are no boundaries on tier 1 and paste none), both seams drain on their clean exit alone, never on the trap or ride-end path (a trapped body's fires stay queued for the teardown, tier 1's own order). The kept-frame face: a ride that ends before the body does mirrors the page's claim spans and establishment bands into the kept entry frame's own stack slots at the seam's exit, re-run at every refusal so a resumed restart overwrites the parked run's witness — the teardown walk reads the same witness and fires the same hooks in the same order either tier. The signal face is the context's stamp word (bumped at every queued fire, cleared at every drain; a new queue site must bump, a new drain must clear) and the FiresTrap record kind carries a refused drain's stashed trap (the HostedTrap face's spelling). Landed: the fires door stencil and pastes (crates/ds-jit), the stamp, the drains, and the mirror (crates/ds-vm), the tier-pair pins (crates/ds-cli/tests/tier_pair_deinit.rs — teardown_deinit.ds and closure_capture_hooks.ds byte-identical across tiers, the parked-kept drain leg riding cut_pass). Suites: ds-vm + ds-jit + ds-rt 1099/1099 green; the corpus repro answers tier-1-identically post-fix, deterministic 5/5 (start / freed cut / t). Known residual, recorded on the runtime-memory board: a plain-call compiled callee parked mid-chain (a cargo park inside a page chain) has no frame to mirror into — its claims ride the ledger alone and a cancel-while-parked fires no hook; the corpus finding is entry-based and this lane's fixtures never park a chain callee, so the mirror face extends there only if a corpus leg ever names it. Pre-existing reds, verified on main: ds-rt's items_after_test_module clippy deny and the docs/en/reference.md doc drift (both binaries' `ds doc` output byte-identical, both differing from the checked-in file).
