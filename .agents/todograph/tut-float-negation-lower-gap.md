---
id: tut-float-negation-lower-gap
description: float unary negation passes the check and refuses at lowering (DS4009), while the tutorial's frozen operator table teaches unary - unqualified
status: done
priority: 2
type: task
tags: [tutorial, lower, audit]
assignee: r19lang
created_at: 2026-12-14T21:04:59.769554048Z
updated_at: 2026-12-14T21:53:09.579367667Z
done_at: 2026-12-14T21:53:09.579367667Z
---
Found on lane r19fmt's tutorial fence audit (2026-12-15, machine-made, against 413f3b141): the checker types float unary negation fine, and a const-folded literal `-1.5` embeds, but any runtime float negation refuses to lower — `fn neg(x: float) -> float { -x }` answers `error[DS4009]: a unary operation is outside the M3 runtime contract (only int negation and boolean not are in the M3 contract); the checker accepted it, the uop set does not cover it`. The tutorial (docs/en/tutorial.md, "Control flow") pins the frozen precedence table as "postfix calls and subscripts, unary `!` `-`, ..." with no int-only caveat, and the values section teaches float faces (`x.abs()`, wrapping negation `-%` being int-specific but plain `-` unstated), so a reader writing `-x` on a float hits a refusal the tutorial never names. Evidence: `ds run` of `fn neg(x: float) -> float { -x }` / `println(str(-1.5))` under the worktree ds binary; `const z = -1.5` alone passes (folded).

Accept: pick one truth and land it. Either (a) the uop set gains float negation (one f64 negate op; wrapping `-%` stays int-only), or (b) the checker refuses float unary negation at the check with a code and a message naming the `0.0 - x` spelling, and the tutorial's operator paragraph carries the caveat. The current split (checker yes, lowering no, DS4009 at the lowerer) is the worst of the three states: it turns a teaching example into a mid-pipeline diagnostic.

## Ruling (2026-12-15, machine-made, pending author review) — route (a)

The uop set gains NEGF64 (`0x2.4`, dst/src, `c` reserved zero), so the checker's admission and the lowering agree; `-%` stays int-only and `-` over floats never folds to `0.0 - x` — the fold cannot produce the `-0.0` word, which the VM's bit-structural EqF64 observes (`0.0 - 0.0` reads `+0.0`), and a NaN keeps its payload with only the sign bit moving. Route (b) was rejected because it would turn the tutorial's own frozen operator table into a mid-pipeline refusal; route (a) matches the tutorial already teaching unary `-` unqualified.

Landed: ds-abi variant + encode/decode/effects tables, ds-lower `DataOp::NegF64` emission (the unary arm; the int-min literal special case keeps), ds-vm dispatch arm + `DISPATCH_ARMS` pin (now 64 uops + RC pair), ds-jit honest refusal (mechanical arms in `lower.rs`/`defs.rs` — required to compile, refusal-only, no stencil: the body refuses at its own word with `Unsupported`/`NEG_F64` and stays interpreted, its callers refusing with it; the coverage row pins the split).

Pins: conformance/float_negation.ds (values, signed zero, double flip, const parity, NaN face) with the run golden + tier twin in conformance.rs; ds-lower float_negation_e2e (the placed NegF64 face and the `0.0 - x` fold's absence, bit-level `-0.0`/double-flip/const answers, NaN stays-NaN with its sign word flipped — against the VM's own dividend word, since a test-side Rust division can fold to the other NaN sign). The tutorial needs no change. Note: `pitfalls/testing-and-perf.md`'s float-spelling line ("a probe cannot spell a float negation") is stale now, untouched per this lane's red line.
