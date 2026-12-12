---
id: tail-borrow-refusal
description: "A borrowed linear handle in tail position refuses DS4009: serve(l, 1) as the last expression of main refuses; a temporary const binding is the workaround"
status: open
priority: 2
type: task
tags: [lowering, dx]
created_at: 2026-12-10T20:32:00.54965144Z
updated_at: 2026-12-10T20:32:00.54965144Z
---
Review finding #15 (lane, /tmp/dsprobe-net/repro_tail.ds): a borrowed linear handle in tail position refuses DS4009 - `serve(l, 1)` as the last expression of `main` refuses and the workaround is `const code = serve(l, 1)` then `code`. Section 5.5 records the same class for server-shaped functions generally. Lowering tail-transfer staging of borrowed arguments; the checker already accepts the shape. P2.
