---
id: frame-cap-budget-diagnostic
description: The 256-slot frame ceiling rejects ordinary functions and derives with no span and no budget report; raise-or-split needs a ruling, the diagnostic does not
status: in_progress
priority: 1
type: task
tags: [M6, lowering, dx]
assignee: lane-derive
created_at: 2026-12-10T20:33:06.307034879Z
updated_at: 2026-12-10T21:53:57.894942293Z
---
## Current state
Review finding #10 and P1-3 (docs/reviews/2026-12-11-language-and-dx-review.md): the 256-slot frame cap refuses ordinary data-heavy functions and a 7-field from_json derive at 258 slots, with no span and no budget information. Known boundary (the done corpus-real-programs record and pitfalls own the workaround seams); no open card carries this slice.

## Next slice
Two parts. (1) Land the unambiguous half: a spanned refusal that reports the site and the slot budget (used/ceiling, the largest contributors if cheap), replacing the spanless refusal. (2) Investigate raise-vs-split for the ceiling itself (frame cost model, VM slot economics, the elided-slots release profile's interaction) and record a machine-made recommendation on this card pending author review.
## Part 1 landed (2026-12-11, lane-frame, machine-made)

Landed on `lane/r12-frame` (worktree `r12-frame`): the frame-cap refusal is now a spanned DS4032 (`FrameSlotsExhausted`, new registry row, `docs/en/errors.md` regenerated through the drift gate) minted with the lowering's `cur_span` — the crossing allocation mid-walk, the body block at finalize — carrying the budget line (need against the 256 ceiling with the body + staging decomposition). Per-binding or per-temp contributor buckets do not exist in the slot accounting, so none are reported; the only cheap decomposition is the frame's own two areas. Before: `the frame of 'wide' needs 257 slots, past the 256-slot cap`, bare line, no span, no code. After: `error[DS4032]: the frame of 'wide' needs 257 slots against the 256-slot cap (257 body + 0 staging); split the body into helpers` with the span on the binding whose allocation crossed. Pins: ds-lower `width_limits` (text, code, span, field decomposition), `derive_refusal` (both derive walks keep the 259-slot pins, now spanned), and a new ds-cli e2e `frame_budget_refusal.rs` (hand-written over-cap fn plus the 7-field from_json derive; the derive path shares the seam — `outer#from_json` refuses DS4032 at the crossing field over the real ambient, 257 slots; `ds check` stays clean since the ceiling is a lowering fact).

## Raise-vs-split ruling (2026-12-11, machine-made pending author review)

Recommendation: hold the ceiling at 256. The landed diagnostic is the user-facing answer; route near-term relief at the derive families (split a synthesized walk into helper members when the single-body walk would cross — the synthesizer owns both sides, no ISA or ownership invariant moves); reopen an ISA raise only on measured pain a helper split cannot express naturally; auto-splitting arbitrary bodies stays the last resort.

Grounds in the layout code: the ceiling is the 32-bit fixed uop encoding's u8 slot fields (opcode byte, then a/b/c as u8 slots or one u16 — three 9-bit slots cannot fit the word; LuaJIT register parity), so 512/1024 is an ISA format break across tier-1 decode, the copy-and-patch stencils, the bytecode-to-SSA lowering, the REPL splice and every artifact (format bump + ambient regen), never a constant edit. Memory is not the constraint: a frame costs its slot words (8 B each) on the fiber's flat segment plus one 24-byte CallInfo — about 2.1 KB at 256, 4.1 KB at 512, 8.2 KB at 1024 — popped by cursor truncation, and the per-slot mark and claim bitmaps scale one word per 64 slots (`SLOT_WORDS` 4, then 8, then 16), trivial at these sizes. Measured pressure is real but bounded: the ten-program corpus hit the cap 9 times (a nine-binding report fn at 257 slots, a four-binding parser arm at 264), the manual workaround is mechanical (one helper per report section or parser arm tail), and the derive families are the one structural growth source (item 140/145 multiword staging: every field's reader stages its whole span, so a 7-field nested record's from_json walk crosses at 257/259 slots while a plain 7-int-field record stays far under). Auto-splitting a body into frame-sharing segments would touch every frame-shaped ownership invariant (claims anchor frame words, every exit clears the placement map, tail transfers slide frames, span marks ride regions) — a large, high-regression-risk round whose benefit only over-cap bodies ever see.
