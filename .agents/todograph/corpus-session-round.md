---
id: corpus-session-round
description: "Corpus round over the session's landed hook/read behaviors: the conformance fixtures pinning them through ds run, with the not-yet-landed lanes skipped"
status: done
priority: 2
type: task
tags: [M7, conformance]
assignee: lane-cc
created_at: 2026-12-02T22:44:44.482848973Z
updated_at: 2026-12-04T08:14:22.8632359Z
done_at: 2026-12-02T22:44:44.496932251Z
---
Landed (all fixtures fmt-canonical, goldens pinned from live runs, the ds-cli conformance target 36 -> 44 entries, base 6b9f4122):

- Borrowed box reads (commit 0ca60fac): conformance/box_borrowed_reads.ds — the one-word claimed payload read answering in a helper frame beside the field projection, the scalar-word and Ref-word held values read into a const firing the container's hook exactly once; conformance/box_borrowed_reads_refusal.ds — the var over a claimed borrowed read checks clean and refuses at the lowering door (DS4009, copy-out-of-a-borrow). Entries: the_borrowed_box_reads_answer_one_word_and_fire_the_hook_once, the_var_over_a_claimed_read_refuses_at_the_lowering_door (asserts exit 1, empty stdout, the DS4009 seam line).
- Nursery exit hooks (bea451a9): conformance/nursery_exit_hooks.ds — a completed child's unused claimed box and capturing closure fire before the join reports. BOTH executor modes pinned (the brief's flag caveat answered: the gate's new run_golden_with helper prepends ds run's --multithread-executor ask, so no in-process spelling or skip was needed). Entries: the_completed_childs_exit_hooks_fire_before_the_join_reports + the_child_exit_hooks_fire_the_same_under_the_multithread_executor.
- Cross-store fire (acb86999): conformance/crossstore_join_fire.ds — a child returning a claimed box rides the join answer into the joiner's store; the fire lands at the joiner's next boundary after the join, exactly once. Both executor modes via the same mechanism. Entries: the_cross_store_join_fire_lands_at_the_joiners_next_boundary + the_cross_store_fire_lands_the_same_under_the_multithread_executor. The user-facing position pin: the kept box fires before the joiner's first print, the returned box after it — the two fixtures pin both sides of that line.
- Closure capture facts (545a574e): conformance/closure_capture_hooks.ds — a deinit capture beside sibling captures fires its own window alone, two claims in one lambda fire in capture order, a catchall binder over a captured union fires once; conformance/closure_capture_refusal.ds — the consuming move-out of a captured copy refuses at the lowering door (DS4009, the copy-out rule). Entries: the_capture_hooks_fire_once_per_claim_in_capture_order, the_consuming_move_out_of_a_capture_refuses_at_the_lowering_door.
- style(5950ff94): conformance/never_refusal.ds was one blank line off the current formatter's canonical form (pre-existing drift, conformance/** ownership) — reformatted.

Skipped with reason:
- Mut-window gate widening: NOT landed — the solve-core audit filed the bypass (card a4-mut-window-chain-bypass, open; no landing commit on main). The corpus item lands with that lane.
- Caller-kind owning copy (item 173): the ruling landed docs-only (ed14f8c7, 76512a1e); the migration code has not — main's var_tuple_elements still refuses a var element over a type variable. The corpus item lands with the migration commit (its card 183 owns the residual).
- fmt script-entry shape: conformance does not gate fmt at all (fmt's pins live in the ds-cli fmt suites), so per the brief's own condition it is skipped.

Observations for follow-up (not this card's slices):
- `ds fmt --check conformance/*.ds` trips over syntax_ts_heart.ds: fmt's script reading refuses DS1015 (top-level script statements beside the file's declared main) while the ds-parse conformance gate parses the file clean — the open check-entry-reading-parity card owns this overlap; until it lands, the CI ds-fmt job cannot run a bare-glob corpus check.
- ds-cli::dsi_surface's four LSP tests time out at nextest's 120s on this box; verified reproducible on a pristine checkout (stash check), so pre-existing/environmental, not this round's diff.
- Adjacent seam observed while probing (crate pins only read scalar fields through a claimed borrowed const alias, and the fixtures follow): reading a Ref-word field (a string field) through the alias after the fire traps "reference 0 names no heap object" (a later read after a len call) or answers the empty string (first read in an interpolation) — worth its own probe card if a program ever reads a Ref field through a borrowed box read.
- Resolved (6a6df462, lane-sg): the fmt-gate overlap above landed corpus-side after the check-parity keying (98bcebc6) made it real — syntax_ts_heart.ds now stages under conformance/library/ beside its own ds.pkg (the fixtures/negative/entry precedent: the manifest pins the library reading for every verb), so the CI ds-fmt bare-glob gate exits 0 again (129 files unchanged); the file moved byte-identical (100% rename), check answers its 9 staged leftovers in place, and the header-discipline/affine/effects/fuzz/perf/README-completeness gates resolve it through conformance/library/; the conformance suite stays 44/44; packages/ was rejected as the home (its no-golden grammar forbids the header's bare `run` stages and its check leg pins reject-only noise)

## Coverage audit (2026-12-04, lane corpusaudit2)

Landed corpus cases over documented runnable gaps: `generic_application_surface.ds` (multi-case generic enum applications, the applied union member, the nested application, the qualified and named payload spellings), `chan_surface.ds` (the deinit-carrying payload doors), `box_surface.ds`'s claimed held-value doors, `arena_surface.ds`'s checked-reference items (its purpose's stale "until the read-side aliasing round" clause retired), and the tag_resolution DS2005 pair pins in the ds-check gate.

Remaining ideas:
- `cell[t]` has no corpus surface file: the design-decision landing and the ds-cli `cell_face` e2e pin it, but `docs/en/status.md`'s "The lowered subset" never mentions the cell, so the corpus row waits on that documentation (status.md is outside this lane's ownership).
- A rendered checker-diagnostic byte golden belongs in the ds-cli `negative_goldens` suite, not the corpus; the corpus pins the tag_resolution DS2005 two-span shape structurally in ds-check's gate instead.
- The tier-pair differential fixtures stay in crates/ds-vm's tier-pair suite: they pin host codegen, not a user program.
- The channel's parked and deadline doors stay in `chan_e2e` and the ds-cli chan suite: their output depends on the scheduler, not on a corpus shape.
- A cyclic graph built through `ref[t]` stays in `ref_e2e`; the corpus item holds the reference in a struct field, its copy and two-word `==`, and a deref, because a fresh arena handle cannot name a not-yet-inserted node without an update door.

Follow-up surfaces with no corpus item (each already has a crate e2e pin, so a corpus row needs a surface round that wants user-facing coverage):
- the call-site named-instance selection `x.f() as name` (`crates/ds-cli/tests/named_instances_e2e.rs`);
- the computed callee `f()()` and `fs[i]()` (`crates/ds-lower`'s callable-word suites);
- the fn-typed field's dot-call `a.f(x)` (`crates/ds-cli/tests/fn_field_face.rs`);
- the cell's `get`/`set` surface (`crates/ds-cli/tests/cell_face.rs` and the `cell[t]` design-decision landing), blocked on the status doc naming the cell in "The lowered subset".
