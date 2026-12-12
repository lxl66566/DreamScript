---
id: tail-borrow-refusal
description: "A borrowed linear handle in tail position refuses DS4009: serve(l, 1) as the last expression of main refuses; a temporary const binding is the workaround"
status: done
priority: 2
type: task
tags: [lowering, dx]
assignee: lane-flow
created_at: 2026-12-10T20:32:00.54965144Z
updated_at: 2026-12-11T03:47:45.160812419Z
done_at: 2026-12-11T03:47:45.160812419Z
---
Review finding #15 (lane, /tmp/dsprobe-net/repro_tail.ds): a borrowed linear handle in tail position refuses DS4009 - `serve(l, 1)` as the last expression of `main` refuses and the workaround is `const code = serve(l, 1)` then `code`. Section 5.5 records the same class for server-shaped functions generally. Lowering tail-transfer staging of borrowed arguments; the checker already accepts the shape. P2.

Lane-stall probe note (2026-12-11): the same DS4009 class also fires for `is`-narrowing on a loop-carried union inside a while body — the narrowed union reverts inside the loop body, passing `ds check` but refusing to lower; the httpd probe's body-drain worked around it with the helper-with-match and a fresh const rebind (`/tmp/httpd-lane/httpd.ds`).
