---
id: relaxed-slots-release
description: The shipped release CLI still pays the slot checks the pins elide; decide when the release profile carries relaxed-slots
status: done
priority: 2
type: decision
tags: [performance, release]
created_at: 2026-11-30T14:36:46.770834554Z
updated_at: 2026-12-01T21:05:06.819533087Z
done_at: 2026-12-01T21:05:06.819533087Z
---
Queued from the 2026-11-30 performance comparison: relaxed-slots (the P1 slot-check elision) is a cargo feature that only the pin host turns on — the plain release build that both benchmarks and the shipped CLI use is the checked build, so the pins' -22.4 percent scalar_dispatch Ir is invisible to every user-visible wall-clock number (fib measured flat, 992 to 983ms, while the pins show the elided build's win). Decide when the shipped release CLI carries the feature: the elision's own contract is documented (wrong values on hand-assembled bodies, never UB; fuzz keeps the checked build; the differential profile contract lives in slot_check_profiles.rs). Options: flip the release profile default now, flip after a soak window, or ship a second binary flavor. The charter's tier-1 story leans on this decision.
RULED 2026-12-02 (coordinator, authorized): flip now, before the 0.2.0 tag. The elision contract is sound for every compiler-produced body (wrong values only on hand-assembled bodies, never UB), the differential profile harness is the standing safety net, and a soak window buys no attributable field data. Mechanism: release.yml builds the shipped artifacts with the feature; fuzz and the differential gate keep the checked flavor; benchmarks README notes the flavor change; the wall-clock re-measure rides the next scheduled bench refresh. Implementation card relaxed-slots-flip.