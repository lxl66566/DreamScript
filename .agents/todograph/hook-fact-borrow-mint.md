---
id: hook-fact-borrow-mint
description: "A borrowed deinit capture minted the closure's hook fact and fired the hook twice; a box's flat mid-span claim trapped ArityMismatch at the box's death"
status: done
priority: 1
type: task
tags: [M7, lowering, correctness, deinit]
assignee: lane-v
created_at: 2026-12-03T00:00:00.000000000Z
updated_at: 2026-12-03T00:00:00.000000000Z
done_at: 2026-12-03T00:00:00.000000000Z
---
Measured 2026-12-03 on main 3bc4cca8. Two hook-fact mint holes this review lane closed.

Repro 1: `fn keep(x: res) -> int { const f = () => x.id; println("got ${f()}"); 0 }` at a caller passing `res { id: 7 }` printed `dying 7` / `got 7` / `dying 7` — one premature fire at the closure object's death beside the caller's own scope end. Repro 2: `box[wrap](w)` with `struct wrap { n: int, c: res }` checked clean, lowered clean, then trapped `ArityMismatch { expected: 1, given: 2 }` at the box's death.

Diagnosis: both are mint sites staging a hook fact for a claim the stamp's fire door cannot honor. The capture loop collects `deinit_claims(ty)` unconditionally and stages a stamp fact for every claim, while the post-`ClosureNew` spend loop skips anchors with `!has_claim` — so a borrowed source (a plain parameter, a pattern alias) gets a minted stamp for a claim the frame never owned, and the object's death cascade fires it beside the owner's drop (its decs releasing the owner's words early on a `Ref`-carrying span). `refuse_unowned_claim` (card deinit-copy-double-fire) covered the box payload and channel send but never the captures. The box half: the channel-send path gates its flat stamp on the payload's whole span (a claim anchored inside the span needs the guarded stamp's window encoding) but `box_ctor` never took the gate, so a flat claim at offset 1 with empty guards staged the two-word HOOK_STAMP whose fire door stages the payload's whole span as hook args.

Fix: the capture loop now refuses a borrow capture of a claim-carrying value through `refuse_unowned_claim` (`child_callable`, "a deinit-carrying value captured from a borrow"), so an owning capture (a moved-in or owned value) rides the fact and a borrow refuses loud at lowering — a closure escaping its owner's frame refuses the same way, a fortiori. `box_ctor` takes the channel path's whole-span rule for its flat claims ("a deinit-carrying box payload's nested claim"), so a guarded claim keeps riding the guarded stamp's window encoding and a base-anchored whole-span claim keeps lowering. The capture dec loop's `refs` formula also aligns with the anchor-relative reading every other consumer uses (`emit_drop`/`fire_claim`/`staged_chan_send`, the `Hook` doc) — no behavior change today since every hook mints `span: 0`.

Pins: `crates/ds-lower/tests/deinit_e2e.rs` (`a_borrowed_capture_of_a_deinit_value_refuses` — the flat, the guarded, and the escaping probes refuse before any hook prints; `a_move_parameter_capture_fires_its_hook_once` — the owning capture fires exactly once, in order), `crates/ds-lower/tests/box_e2e.rs` (`a_mid_span_flat_claim_in_a_box_refuses` — the mid-span and the narrower-than-span shapes refuse at lowering). The existing owning-capture, guarded-band, and base-anchored box e2e pins stay green.

Residual: the borrow-capture refusal is the lowering's own (DS4009-class) — the checker's linearity model still admits a borrow capture of a `~Copyable` value, so closing it at the checker (DS3005, the capture row carrying the source's ownership) is the same open alias-model gap card deinit-copy-double-fire records. The spend loop's `has_claim` skip stays as a belt: with the provenance gate every staged claim's anchor is owned. The shape layer's reservation agreement over claim-carrying members is now an always-on assert (`union_claims`) rather than a debug assert, so a violating member fails loudly in release too.
