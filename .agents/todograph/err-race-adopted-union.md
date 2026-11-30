---
id: err-race-adopted-union
description: err over a timer race's adopted union misreads the kept value (fields read 0, hook prints 0) — the extraction re-span over adopted multi-atom unions
status: open
priority: 2
type: task
tags: [M7, S, correctness]
created_at: 2026-11-29T12:56:03.177194229Z
updated_at: 2026-11-29T12:56:03.177194229Z
---
Noticed in the 76-4 race-shape round (lane r1e, 2026-11-29), reproducing on pristine main: `.err` over the timer race's ADOPTED multi-atom union misreads the kept value. `timeout(nanos, f)` where f answers `res | oops` (res a deinit-carrying struct), then an `.err` handler on the raced call — the kept `res`'s field reads print 0 and its hook prints 0. The 76-5 landing (`each kept arm re-anchors and jumps to the join`) fixed the kept member's words and claim for the handler over an adopted union, so the residual points at the extraction family's answer re-span over an adopted multi-atom union (the race's adoption path), not the race crossing itself. The original fixture lived at /tmp/r1e-fix/shape1d.ds (volatile) — re-derive: a deinit-carrying struct answer widened into a raced `t | io_err::timed_out` union via timeout(nanos, thunk), handled by `.err`, the kept value read afterward.

Probe both spellings: the bare kept member read and `.ok` beside it; pin field reads and the hook firing once at the kept value's death. If the 76-5 machinery already covers `.err` and only the e2e pin was missing, the pin alone closes this.