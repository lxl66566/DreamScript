---
id: word1-scratch-budget
description: The six-word trap record shrinks every compiled page's scratch budget by three slots; the coverage boundary no gate pins
status: open
priority: 2
type: task
created_at: 2026-12-04T07:37:33.269254364Z
updated_at: 2026-12-04T07:37:33.269254364Z
---
# The word-1 scratch budget after the chain record

`TRAP_WORDS` grew from 3 to 6 for the chain rows (the calling page's function index and call-site pc, and the callee base's link offset), and the record sits inside the one `SCRATCH_SLOTS = 64` budget every compiled page's scratch map is measured against. A page whose own scratch words plus the record used to fit can now refuse with `Refused::ScratchOverflow`, silently staying interpreted; no fixture crossed the line, so no gate pins the boundary.

Decide one of: raise `SCRATCH_SLOTS`, keep the record out of the page's scratch budget (a separate seam-owned chain buffer), or accept the tighter budget with a pin that names the refusal.

Trigger: the next word-1 feature that grows the per-page record or the scratch map.
