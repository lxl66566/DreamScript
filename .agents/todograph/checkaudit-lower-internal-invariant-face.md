---
id: checkaudit-lower-internal-invariant-face
description: The lowering's internal disagreement refusals ride the user-facing Unsupported face, blaming the user's construct for a compiler invariant breach
status: open
priority: 2
type: task
tags: [audit, diagnostics, ds-lower]
created_at: 2026-12-04T04:57:54.088248071Z
updated_at: 2026-12-04T04:57:54.088248071Z
---
Sites (all minting LowerError::unsupported, whose rendered face is 'is outside the M3 runtime contract (the checker accepted it, the uop set does not cover it yet)' pointing at the user's code): crates/ds-lower/src/shape.rs:619 (a walked shape with no runtime form), shape.rs:801 (an applied atom with no substitution), func/text.rs:111 and :149 (no solved dispatch), func/callable.rs:1108 (no solved parameter record), callable.rs:1159 (the capture collector missed a use's shape), func/calls/evidence.rs ~:488 (the plan's discovery planned no body for this site: 'the walk and the discovery disagree'), and the inherent no-body refusal beside it. Each of these is a compiler-internal invariant breach the reason asks the user to 'report the construct' for, yet the outer text claims the user's construct is outside the runtime contract — the exact seam the parser's internal-error round fixed for DS1021 (one internal_error constructor with a dedicated code, so an internal failure never renders as a user syntax problem). Proposed slice: one LowerError::Internal variant (or an internal flag on unsupported) whose rendered face names a lowering invariant breach and asks for a bug report, keeping the genuine construct refusals (the real runtime-contract gaps) on the current face; route the 'report the construct'/'disagree' sites to it.