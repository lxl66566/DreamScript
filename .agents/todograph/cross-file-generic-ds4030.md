---
id: cross-file-generic-ds4030
description: A generic free fn called from another file in one package answers the internal DS4030 lowering error with no span; the same call in one file works
status: done
priority: 1
type: task
tags: [M6, correctness, lowering]
assignee: lane-ds4030
created_at: 2026-12-10T19:51:44.861687762Z
updated_at: 2026-12-10T20:31:46.42215054Z
done_at: 2026-12-10T20:31:46.42215054Z
---
## Current state
Verified P1 finding #4 in docs/reviews/2026-12-11-language-and-dx-review.md.

Repro (review section 10): package with shapes.ds `pub fn total[t](xs: list[t]) -> int { xs.len() }` and main.ds calling it; `ds run main.ds` answers `error[DS4030] internal lowering error: the plan's discovery planned no body for this call into a free generic fn; the walk and the discovery disagree`.

This is an invariant breach surfaced to users, a check/lower disagreement between the discovery walk and the per-file body walk.

## Next slice
Prefer fixing the discovery disagreement. If the fix is too deep for one round, land a clean spanned refusal that names the actual boundary instead of the internal sentence, and record the residual here.

## Resolution (lane-ds4030, 2026-12-11)

Fixed at the root, branch `lane/r12-ds4030` commit `1ae3020e` (worktree `/root/programs/DreamScript-wt/r12-ds4030`).

Root cause: the plan's discovery walks each item's body when the item plans, while free generic fns and generic impl members registered only when their own item planned. A call site in an earlier item (an earlier file included — main.ds sorts before shapes.ds) found `plan.generic_fn(def)` / `plan.generic_member(..)` `None`, planned no body, and the lowering answered the internal DS4030. Declaration-order dependence, not cross-file per se: one file with the caller above the declaration reproduced it.

Fix: a plan-ahead sweep in `lower()` registers every free generic fn and generic impl member ahead of the item loop, through record builders (`register_free_generic`, `generic_member_record`) shared with the item loop so the two spellings cannot drift. Registration mints no table entry, so the plan's append order stays a pure function of the trees; each item's planning re-registers through the same builders. Trait default bodies needed nothing (their ONE body plans at declaration unconditionally, so they were already order-safe). DS4030 stays internal-only.

Regression pin: conformance package fixture `ds4030_cross_file_generic` (entry calls a later member file's `pub(pkg) fn total[t]`, run golden byte-pinned; the gate verified to fail on a corrupted golden).

Verification: two-file repro, reversed same-file order, and one-file spelling all print 3; cross-file generic member and monomorphic member unchanged; the multi-word trait-default case keeps its spanned DS4009. `cargo nextest -p ds-lower --release`: 1072 passed. `cargo nextest -p ds-cli -p ds-pins --release`: 978/981 passed, the 4 failures (dev_hot torn-save, repl query riding, real_module_diff tier switch, pin_bake gungraun Ir drift) each verified failing identically on the base commit — pre-existing environment failures, not this change. fmt and clippy clean for ds-lower; `tools/check_comment_refs.py` fails identically on base (pre-existing budget overage).

Residual: none for this card. Adjacent observation for future cards: block-local generic fn statements (`func.rs` register_generic at lowering time) key off their own body's walk and cannot cross bodies, so they carry no such hazard; the sweep covers item-level declarations only, which is where the drift lived.
