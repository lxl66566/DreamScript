---
id: narrowing-loop-spawn-bodies
description: "Union narrowing dies at loop and spawn bodies: after if l is net_err { return }, accept(l) in a while re-checks the whole union; helper+match workaround"
status: done
priority: 2
type: task
tags: [check, diag]
assignee: lane-flow
created_at: 2026-12-10T20:31:58.104816269Z
updated_at: 2026-12-11T03:47:45.161132989Z
done_at: 2026-12-11T03:47:45.161132989Z
---
Review finding #14 (lane, /tmp/dsprobe-net/repro_narrow.ds; documented pitfall) with section 5.4's spawn face: after `if l is net_err { return }`, `accept(l)` inside a `while` still checks against the whole union, and narrowing does not survive into spawned bodies either, so the natural `is` hand-off of an owned handle to a child refuses. The documented workaround is a helper fn with a `match` inside. Checker flow-typing across loop back-edges and spawn/closure entry; no semantic change. P2.
