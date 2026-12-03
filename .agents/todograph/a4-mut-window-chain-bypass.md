---
id: a4-mut-window-chain-bypass
description: A mut-window argument that is not a bare path escapes every receiver gate; two spawns mutated one arena through w.a while touch(a) refuses DS3008
status: done
priority: 1
type: task
created_at: 2026-12-02T21:58:03.657832682Z
updated_at: 2026-12-02T22:21:15.450611809Z
done_at: 2026-12-02T22:21:15.450611809Z
---
## Current state

tip ca81b233. The `mut` window receiver gates (`check_mut_window_args`, crates/ds-check/src/type_of/call/window.rs:53) refuse the four unprovable spellings for a `mut` parameter's argument: const receiver (DS3006), iterated binding (DS3007), nursery-outlived binding (DS3008), shared cell. Every gate runs only after `let Expr::Path { path, .. } = peel_paren(arg) else { continue }` (window.rs:63), so any argument that is not a bare binding path — a field chain, an index chain, a call answer — skips all four gates silently. The deref spelling has its own check (window.rs:59) and is the only compound shape gated.

## Repro

Run at ca81b233 (`ds check`/`ds run`, scratch p/):

1. `touch(mut a: arena[int])` called `touch(a)` inside `nursery { spawn { touch(a) } }` refuses DS3008; the same program spelled `touch(w.a)` (`var w = W { a: arena[int]() }`) checks clean and RUNS: two spawned children open mut windows over the one parent-outlived arena through the field, and the run prints raced observations (`1` then `2` then final `2`) — exactly the drive-interleaved mutation the DS3008 refusal exists to bar, now with no sequenced observer.
2. `const a = arena[int](); touch(a)` refuses DS3006; `const w = W { a: arena[int]() }; touch(w.a)` checks clean, mutates the arena in place through the const struct (`w.a.len()` grows 1 -> 2).
3. `for x in xs { bump(xs[0]) }` checks clean while `bump(xs)` refuses DS3007; value-collection windows copy (per the 2026-11-27 ruling), but the arena domain's window is real and shared.

Probes: audit-solve-scratch/p/p4_nursery_field.ds, p/p3_arena_field.ds, p/p3b_arena_const.ds, p/p1f.ds, p/p1g.ds.

## Cause / owning site

crates/ds-check/src/type_of/call/window.rs:63 — the single-`Expr::Path` peel ahead of the gate ladder. The same gate shared by assignment (`gate_mut_window_root`, place/gate.rs) keys on the chain root and so gates chains; the call-site window door does not. Lowering stages what the argument walk produced; the exclusivity proof is compile-time spelling only, so an ungated compound argument is a window with no proof.

## Next slice

Decide the surface first: refuse every non-bare-path `mut` argument (the spelling-is-the-proof rule the DS3006 wording implies), or gate compound chains by their root the way the assignment door does. Either way the DS3008 nursery gate must see through field/index chains to the root binding before any spawn can hold a window the checker cannot attribute.
Landed 2026-12-03 on lane/mut-window-gate (rebased onto a4fa8566): 6e916d2e fixes it, 7aef660d reseats the two dsmod generators last-in-order. The call-site door (crates/ds-check/src/type_of/call/window.rs) now classifies every mut argument by storage reach: a bare path keeps the four gates exactly, a field/index chain gates root-keyed on the same ladder (cell, DS3007, DS3008, DS3006, exact texts), a chain rooted at a reference deref refuses like the direct spelling, and an argument rooted in no spelled storage (a plain call's answer, an operator result, a projection over either) refuses DS2001 naming the silent drop it prevents. A value born at the argument's own spelling (literals, constructions, ctor applies, minted cases) stays legal per the landed fresh-rvalue ruling, so crates/ds-check/tests/lists.rs keeps its green pin. Paren-peeling ruled a spelling nicety and pinned deliberate: touch((a)) gates (Paren parses distinct from Tuple). Pins: crates/ds-check/tests/mut_window_gates.rs (8 tests; the five regression pins verified red-at-base by stashing the src fix, the four audit repros refuse DS3008/DS3006/DS3007/DS2001 at the root, bare-path texts unchanged, assignment-door parity shape pinned). End-to-end: the five audit probes refuse at ds check exactly as goldened; the var-root chain still runs and carries the arena mutation. Suites: ds-check 585/585, ds-lower 924/924, ds-cli 756/756, build_identity_watch 3/3, clippy +stable clean.
