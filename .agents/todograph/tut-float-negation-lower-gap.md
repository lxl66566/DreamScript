---
id: tut-float-negation-lower-gap
description: float unary negation passes the check and refuses at lowering (DS4009), while the tutorial's frozen operator table teaches unary - unqualified
status: open
priority: 2
type: task
tags: [tutorial, lower, audit]
assignee: r19fmt
created_at: 2026-12-14T21:04:59.769554048Z
updated_at: 2026-12-14T21:04:59.769554048Z
---
Found on lane r19fmt's tutorial fence audit (2026-12-15, machine-made, against 413f3b141): the checker types float unary negation fine, and a const-folded literal `-1.5` embeds, but any runtime float negation refuses to lower — `fn neg(x: float) -> float { -x }` answers `error[DS4009]: a unary operation is outside the M3 runtime contract (only int negation and boolean not are in the M3 contract); the checker accepted it, the uop set does not cover it`. The tutorial (docs/en/tutorial.md, "Control flow") pins the frozen precedence table as "postfix calls and subscripts, unary `!` `-`, ..." with no int-only caveat, and the values section teaches float faces (`x.abs()`, wrapping negation `-%` being int-specific but plain `-` unstated), so a reader writing `-x` on a float hits a refusal the tutorial never names. Evidence: `ds run` of `fn neg(x: float) -> float { -x }` / `println(str(-1.5))` under the worktree ds binary; `const z = -1.5` alone passes (folded).

Accept: pick one truth and land it. Either (a) the uop set gains float negation (one f64 negate op; wrapping `-%` stays int-only), or (b) the checker refuses float unary negation at the check with a code and a message naming the `0.0 - x` spelling, and the tutorial's operator paragraph carries the caveat. The current split (checker yes, lowering no, DS4009 at the lowerer) is the worst of the three states: it turns a teaching example into a mid-pipeline diagnostic.
