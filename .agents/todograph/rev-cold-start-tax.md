---
id: rev-cold-start-tax
description: The cold pipeline startup regressed about 1.65x since the 11-20 table; find the cost drivers and rule a diet
status: open
priority: 1
type: task
tags: [performance, regression]
created_at: 2026-11-30T14:36:40.386517845Z
updated_at: 2026-11-30T14:36:40.386517845Z
---
Found by the 2026-11-30 table refresh with a same-day, same-machine A/B (the ac6a4738 tree rebuilt and re-benched beside HEAD): the cold pipeline regressed hard while the kernel suite stayed flat. Startup medians over 30 runs, old tree vs HEAD, both release builds, exclusive lock: floor 4.9 to 5.1ms (noise), trivial 19.6 to 32.3ms (+65%), small-real 18.6 to 32.6ms (+76%), warm 4.1 to 4.7ms (+14%). The interpreter baselines and fib did not move (python fib 431 to 428ms), so this is software, not the machine. The growth sits in the front half of the cold run (parse to install): the window carried the top-level `?` boundary widening (the folded entry carrying the whole failure taxonomy), the exhaustiveness value-test walk, supertrait obligations, alias and replay registrations, the claim planning and deinit crossings, and the ambient surface's breadth. Investigate the cold path's cost drivers (instrument or bisect the window's commits), then decide a diet: the boundary widening and the checker walks are the first suspects; warm's +14% is the artifact install cost growing with the surface. The nursery kernel's +40 percent measured the same day is a separate known purchase (the cancel and deadline observation on CALLT and CALLTG transfers, the B3 fix), not part of this card.
