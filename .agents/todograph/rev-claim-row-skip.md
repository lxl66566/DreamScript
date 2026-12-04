---
id: rev-claim-row-skip
description: Full KSTR claiming-row validation skip needs row-owned counts and a free-timing ruling, parked pending the author ruling
status: open
priority: 3
type: task
tags: [performance, parked]
created_at: 2026-11-29T22:01:33.16060713Z
updated_at: 2026-12-04T08:13:29.812286625Z
---
Residual from rev-perf-vm's P3: a claiming (claim-filled) intern row keeps its per-hit O(len) validation because the id can dec away mid-frame and be recycled, so first-validation-suffices is unsound without changing free-timing observables. A row-owned count (the row holding its own claim count and dying only when it reaches zero) would buy the skip for the claiming-heavy kernels, worth about 0.2 to 1.1 percent there, but it changes when rows die. Needs an author ruling on free-timing before anyone lands it.

verified 2026-12-02 (lane-audit): premise stands — the borrow-intern claim-pin discipline stands (object.rs:1582-1594 pins the row surviving claimant churn), so the per-hit validation stays the sound default pending the author ruling.Re-checked 2026-12-04 (lane cacheaudit): the tier-1 cache audit re-confirms the split — a pinned row (the borrow intern's canonical copy) serves with no per-hit validation, and every `release_pins` door reclaims the fiber's rows in the same breath (`die_current`, `drain_claims_except`, the fire door's second release, the nursery drains), so no pinned hit can name a freed id; the claiming rows keep the content re-validation the park rests on.
