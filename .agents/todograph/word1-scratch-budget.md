---
id: word1-scratch-budget
description: The six-word trap record rides the compiled page's one scratch budget; the coverage boundary pin
status: done
priority: 2
type: task
assignee: lane-scratch
created_at: 2026-12-04T07:37:33.269254364Z
updated_at: 2026-12-04T13:10:00.506547Z
done_at: 2026-12-04T13:10:00.506547Z
---
# The word-1 scratch budget after the chain record

`TRAP_WORDS` grew from 3 to 6 for the chain rows (the calling page's function index and call-site pc, and the callee base's link offset), and the record sits inside the one `SCRATCH_SLOTS = 64` budget every compiled page's scratch map is measured against. A page whose own scratch words plus the record used to fit can now refuse with `Refused::ScratchOverflow`, silently staying interpreted; no fixture crossed the line, so no gate pins the boundary.

Decide one of: raise `SCRATCH_SLOTS`, keep the record out of the page's scratch budget (a separate seam-owned chain buffer), or accept the tighter budget with a pin that names the refusal.

Trigger: the next word-1 feature that grows the per-page record or the scratch map.

2026-12-04: ruled the record stays in the page scratch map, charged on top of the page's own words rather than moving to a second seam-owned buffer, which keeps one seam array and the widest compiled subset — `SCRATCH_SLOTS` now reads `TRAP_WORDS + 64`, so a record growth widens the one buffer instead of silently narrowing the page's own span below the 64 words the round budgeted (the literal 64 had already cut it to 58). The boundary is pinned by `the_scratch_budget_admits_its_boundary_and_refuses_one_word_past` (`crates/ds-jit/tests/word1.rs`): a leaf whose own span fills the budget compiles, answers its staged word through the seam's buffer, and one word more refuses with `Refused::ScratchOverflow`, with the page's own span held to at least 64 words so a budget that stops charging the record reds.
