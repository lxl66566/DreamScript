---
id: session-artifact-reseat
description: Reseat the .dsi prefix and spliced dsmod over the session composition with the shape-keyed tiers, together with card 182 slice 2's registration flip
status: open
priority: 2
type: task
deps: ["182"]
tags: [performance, ambient, sequenced]
created_at: 2026-11-30T17:33:13.665850481Z
updated_at: 2026-11-30T17:33:13.665850481Z
---
Where the cold-start diet stops today. The precompiled tree tier serves the session shape since 2026-12-01 (cold trivial 282.07M -> 60.63M Ir, wall 32.4 -> 12.9 ms), but `ambient.dsi` and `ambient.dsmod` are still minted over the merged composition and their gates are explicitly `Merged`, so a cold session still pays analyze (17.4M Ir) and lowering (31.2M) fresh. The design pass measured the full reseat at ~36M Ir (~8.5 ms) but it re-keys every artifact, breaks three splice gates, and regresses undeclaring package compiles about 6x unless the undeclaring registrations flip to the session composition in the same landing (never mixed readings). It is a product decision, not only a perf one, so it waits on card 182 slice 2. Prerequisites already in place: the `AmbientShape` enum with `source`/`of`, the header as sole discriminator, the per-shape blob parks, and the drift-gate pair.