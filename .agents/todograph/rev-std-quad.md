---
id: rev-std-quad
description: "@std quadratic members: zip/enumerate/take/scan/pad per-element concat; plus D1 hex(i64::MIN) trap and D5 stale M3 message"
status: open
priority: 1
type: task
tags: [review, performance, correctness]
assignee: lane-d
created_at: 2026-11-29T20:34:54.003541566Z
updated_at: 2026-11-29T20:34:54.003541566Z
---
Review 2026-11-29 sections 5.3, 4.1 D1, 4.2 D5, order item 3. ambient.ds:598-657 and bodied.ds:90 build lists with out = out.concat([(x)]) per element (zip 5000x5000 38.5s, enumerate 20k 6.2s); pad_left/pad_right ambient.ds:373-395 rebuild strings per char. Switch to amortized push / builder style. D1: hex on i64::MIN overflows the -n in ambient.ds:351-353; format without negation overflow. D5: flow.rs:263-268 still says the stdlib traits arrive at M3; replace with current guidance for both hit sites.
