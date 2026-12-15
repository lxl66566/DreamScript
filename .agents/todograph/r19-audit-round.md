---
id: r19-audit-round
description: "Fresh audit round r19: post-landing review of the recent tier-2 faces"
status: done
priority: 2
type: task
tags: [audit, jit, tier2]
assignee: r19audit
created_at: 2026-12-14T20:19:45.361118479Z
updated_at: 2026-12-14T20:39:58.320219299Z
done_at: 2026-12-14T20:39:58.320219299Z
---
# r19 fresh audit round: the recent tier-2 landings, no prior knowledge

Scope: the main tip's recent feat/fix/perf/test commits — 26451e31d (interior folds, merged via 5e5eecb15 — the twin id is the merge commit, not duplicate work), d2862eefc (world-op face), adc045997 (claiming intern row pin), 6cf645956/f60dfd869 (assumption seat; the twin is merge+commit), 538c2cb4 (version-wide pool rebase).

## Findings

### F1 (P1, fix landed on this lane): the register call-out sites skip the staging checks tier 1 performs

- The writer's `call_sites` validates staged args only for window rows and generic rows. The register-class native rows (since the scalar-show landing) and the new platform rows (d2862eefc) pass any `args` through: `crates/ds-jit/src/word1.rs` `call_sites` `Callee::Native` arm (the non-window branch falls through with no checks) and the `Callee::Platform` arm (coverage check only).
- Tier 1 traps both shapes at the call boundary: `crates/ds-vm/src/vm/call.rs` `invoke_native` refuses `staged < nf.params.len()` (`StagingTooSmall`) and every kind mismatch against `nf.params` (`TypeMismatch`, the Raw wildcard and the Ref-vs-Fn exemption admitted).
- Tier 2 serves both: the shims rebuild the argument list from the row's own params (`crates/ds-vm/src/vm/word1.rs` `native_call_body` / `platform_call_body`, `row.params.iter().zip([a, b])`), decoding a missing register word as raw 0. A corrupted site therefore diverges: tier 1 a `CallLayout` trap, tier 2 a served body (or a different trap).
- Same corrupted-module class the window rows' own pin spells ("a staged Bool where the row names I64 refuses SlotKind, the honest shape compiles whole"); the register class just never got the mirror. Reachable only past the checker (hand-assembled stream), but the tier-pair contract refuses exactly this class everywhere else.
- Fix (this lane, audit-fix commit): a `check_register_staging` face in the writer — count floor and the `invoke_native` kind predicate, shared by the native and platform register arms — plus writer pins for the under-staged, kind-mismatched, and over-staged (legal) shapes.

### F2 (P2, recorded): dead clause arm in `enter_assumption_site`

- `crates/ds-lower/src/func/member.rs` `enter_assumption_site`: the `(&ctx.subst, clause)` match keeps `(None, Some(solved))`, but the function early-returns when `ctx.subst` is `None`, so the arm is unreachable. It mirrors `enter_member_site`'s match where the arm IS reachable. Harmless; note only.

### F3 (P2, recorded): status.md M8 cell drifts behind the landings

- `docs/en/status.md` M8 still lists "the world-op rows" and "the callable rows" among the faces the remaining mains wait on, and names only the maps main flipping. Post-d2862eefc the world-op rows landed (strings/maps/records mains flip, 0.39x-0.81x) and post-26451e31d the combinators main flips (the interior folds, ~1.0x). Fixed on this lane in the audit-fix commit.

## Verified sound (no finding)

- adc045997 claiming intern pin: `intern` fresh path carries birth-pin + claim (rc 2), promote path one inc beside the claim; every `release_pins` door pairs with `reclaim_fiber_kstr_rows` on the same store/fiber (repl.rs, teardown.rs, fiber.rs, nursery.rs, debug.rs); the KSTR no-validation hit stands on the pin (id cannot die or recycle while the row lives); `retiring_pool_addrs` + `sweep_versions` cover the pool-reuse face at all three install doors; `KstrRows::reclaim(keep)` semantics confirmed retain-predicate.
- 26451e31d interior folds: the writer's Interior named-spelling mirrors the dispatch's `generic_kind_check` Interior arm exactly (leading from the front, final named word at `args` end), the `given > params.len()` mirror refuses the corrupted interior site, the kinds-word nibble bound is guarded by the `staged.len() + 1 > MAX_WORDS` check ahead of packing, `answer_width`'s generic arm refuses `None` with the established `IndeterminateAnswerWidth`.
- 6cf645956 assumption seat: the planned key derivation (member_args over the live-resolved head + substituted clause) matches the recorded arm's `member_instance` call; every unsolved shape (variables left, ambiguous serving member, non-wide substitution, missing clause) returns to the ONE body — a mismatch can only miss a plan, never enter a foreign body.
- 538c2cb4 pool rebase: the loader's merged-pool walk (`for def in &function_defs`) and the lowering's (`records.iter().flat_map(Function::constants)`) are the same table order, the `debug_assert_eq!` trips a walk drift in debug; interpreted loads keep keying KSTR rows on the per-function pools `retiring_pool_addrs` collects, so the version-wide pool's retirement never strands a row key; the `hops_a_page` entry-gate removal is exactly the rebase's point.

## Landing (2026-12-15, machine-made, lane r19audit): F1 fixed on the lane, the round closes

- The audit-fix commit `c90e4f123` (lane/r19-audit, not merged): the writer's `check_register_staging` names the static face tier 1's `invoke_native` checks — the staged-count floor (`args.len() < params.len()` refuses Instruction), the known-kind mismatch against the row's parameters (SlotKind; the `Raw`-typed staged word keeps the seat to the boundary's runtime check — the sub_leaf fixture proved Raw-found staging is the honest join-typed payload shape, so the first cut's stricter predicate was rescored), and the two-parameter ceiling the covered lists' audits already spell. The native register arm and the platform arm share the face, the platform rows reading their declared params from the same NATIVES table the lowering's widths read.
- Pins: `a_register_row_stages_its_named_arities_and_kinds_or_refuses` — the under-staged register site (Instruction), the i64-where-Ref-named register site (SlotKind), the legal over-staged site compiling beside them, and the platform pair (println under-staged and kind-mismatched refusing by name).
- The same commit re-spells status.md's M8 cell for the world-op and interior-fold landings it trailed (F3).
- Gates: ds-jit + ds-vm + ds-lower 2173 green (nextest -j 4, shared flock), ds-cli 1088 green (the golden and artifact gates byte-stable under the new refusals — no honest site regressed), fmt clean, clippy `-D warnings` clean over ds-jit --all-targets.
- F2 (the dead `(None, Some(solved))` clause arm in `enter_assumption_site`) stays recorded, not edited: a comment-level nit inside another lane's face.
- No structural finding warranted a new card: the intern-pin door pairing, the interior mirror, the assumption-seat key derivation, and the pool rebase's walk agreement all verified sound (the evidence above).