---
id: tail-borrow-dispatch-tail
description: "A runtime trait dispatch's CALLTG tail still stages a borrowed deinit-carrying argument through the transfer form; in-place covers Local/Foreign/Bound only"
status: done
priority: 2
type: task
tags: [lowering]
assignee: lane-taildisp
created_at: 2026-12-11T03:47:53.398381764Z
updated_at: 2026-12-12T00:00:00Z
done_at: 2026-12-12T00:00:00Z
---
Residual of tail-borrow-refusal (lane-flow, 2026-12-11): the in-place routing for borrowed deinit-carrying tail arguments (CALL plus post-call flush plus return, the frame-exit claim firing after the callee reads the borrow) covers the Callee::Local/Foreign/Bound targets. A Callee::Evidence tail (the runtime trait dispatch) still lowers through the CALLTG transfer, which the old DS4009 gate never covered, so a dispatch tail with a borrowed deinit-carrying argument keeps the transfer's pre-read claim fire. No committed shape exercises it (a generic body's claims ride the ONE-body gates), so the seam is unmeasured, not pinned. The candidate fix is `borrowed_tail_arg` forcing an in-place CALLTG-plus-return form the dispatch tail stream can carry.

## Ruling (2026-12-12, machine-made): the dispatch tail's borrowed-claim discipline

- The measured seam: the runtime-evidence seat's tail position lowers mid-block today — `is_tail_callee` answers false for the bound-variable site (the name-resolution table carries no `DotRes::Methods` for a bound receiver, instrumented over one-impl and two-impl ONE bodies, dot and qualified spellings), so every measured runtime-seat dispatch tail lowers as CALLG plus post-call flush plus return, and the frame-owned claim fires at the return's exit drops, after the serving body has read the borrow. The CALLTG transfer the residual feared never engages at the runtime seat; the transfer form lives at the static seats (the wrapper and default-body CALLTG pins), where the borrowed-argument route is 2026-12-11's in-place tail.
- The landed fix is the gate-class closure the candidate named: `borrowed_tail_arg` covers `Callee::Evidence(_)` beside Local/Foreign/Bound, so any resolution path that answers a tail-capable Runtime or Covered seat routes the borrowed deinit-carrying argument in place by construction instead of relying on the current `is_tail_callee` accident. The invariant: the frame-reuse transfer and the borrowed-claim in-place route are exact inverses over every callee class — Local, Foreign, Bound, Evidence — and the guarantee yields only at that corner (stack grows one frame per hop through the corner's recursion; every other dispatch tail keeps the transfer).
- The receiver face at the dispatch tier is structurally excluded: a Runtime seat's receiver is a bound variable (claim-blind in the ONE body), and the Covered seat's union receiver refuses anything wider than the dispatch's one word (DS2001, measured over `res | plain` and `int | string`), so no claimed receiver reaches an Evidence tail; the argument face is the whole reachable surface. The consuming (`move`) member has no runtime-seat face either: the checker refuses the seat's argument window with DS3005, so the consuming hand-off stays the static seats' own control.
- Residual, named: a ONE body entered from a concrete site with a deinit-carrying borrowed parameter refuses DS4009 at the entering site's re-span gate (`a deinit-carrying argument into a borrowed union parameter`, stage.rs) — pre-existing on main tip, unchanged by this lane, repro `l.feed(e, r)` over a two-impl trait. The bound site's `is_tail_callee=false` is itself an accident worth its own card if the dispatch tail's frame-reuse guarantee is ever wanted at the runtime seat.
- Pins (crates/ds-lower/tests/deinit_e2e.rs): the runtime seat's in-place shape (no Calltg, no fire in the borrowed-parameter body — the caller keeps the hook), the frame-owned claim firing after the dispatch (Callg before the hook fire, the return after it), the claim-free control (mid-block dispatch unchanged, no fire), and the end-to-end chain golden (each read printing before its hook, each hook exactly once, the heap draining).
