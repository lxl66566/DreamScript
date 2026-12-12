---
id: check-list-linear-get-ds4009
description: A ~Copyable element read out of a list checks clean and refuses DS4009 at run; the check verb should gate the unlowerable read
status: done
priority: 2
type: task
tags: [audit, ds-check]
assignee: lane-chkfixa
created_at: 2026-12-09T20:15:45.960339201Z
updated_at: 2026-12-09T20:59:46.471578073Z
done_at: 2026-12-09T20:59:46.471578073Z
---
Fresh-eyes probe (lane-checkprobe2, worktree r1-checkprobe2 @ main 5c4ed129): `var xs = list[res]()` with `struct res: ~Copyable` carrying a deinit, `xs.push(res { id: 1 })`, then `xs.get(0)` and `.ok((r: res) => r.id)` — `ds check` answers clean (probes/lane-checkprobe2/a10_list_get_linear_element.ds, a10b_list_get_linear_run.ds for the run shape), `ds run` refuses DS4009 "a deinit-carrying union member is outside the M3 runtime contract (the checked-read answer re-spans a plain deinit element with no boundary hand-off) ... the checker accepted it" at the `xs.get(0)` span. No legal copy-out or move-out API exists for a linear element, so the read is unrepresentable and belongs at the check verb — the class precedent probe-checkrun-ds4009-parity (landed dfc42683) moved the handler family's equivalents on the same charter sentence: a checker-clean file must run. Expected: the check refuses the deinit-carrying element read at its own span, or lowering grows the hand-off; observed: clean check, run-time DS4009. Machine-made, 2026-12-10.

Landed 2026-12-10 (lane-chkfixa, lane/chkfix-a): the gate moved to the check verb as DS3009 LinearElementRead. The checker keys the ambient list/map checked reads alone (`type_of/call/select/member.rs`, the inherent-owner seam the channel payload refusal rides) and refuses when the solved result carries a deinit hook, naming the element type in the message and pointing a secondary label at the collection expression. The hook fact is not the affine claim: the checker grew the `deinit_decls` table (the struct walk records the def) and the `ty_carries_deinit_hook` predicate beside `ty_claims_deinit` (the claims walk trigger parameterized), so a `~Copyable` element without a `deinit` body keeps reading out — the exact boundary the lowerer's `deinit_claims` guard enforces, verified with `probes/lane-checkprobe2/a20_list_get_nodeinit_element.ds` (runs clean) against `a10` (refused). Both verbs report the one diagnostic and the run never reaches the DS4009 backstop. Tests: `ds-check/tests/lists.rs` (gate + claimless-clean + nested-field composition), `ds-cli/tests/conformance.rs` (check/run parity, DS4009 unreachable). Also probed the adjacent faces: `box[t].get` over a deinit-carrying held value runs (its borrow seam carries the claim, `a21_box_get_claiming_element.ds`), so the face is exactly the checked optional reads.
