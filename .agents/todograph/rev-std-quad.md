---
id: rev-std-quad
description: "@std quadratic members: zip/enumerate/take/scan/pad per-element concat; plus D1 hex(i64::MIN) trap and D5 stale M3 message"
status: done
priority: 1
type: task
tags: [review, performance, correctness]
assignee: lane-d
created_at: 2026-11-29T20:34:54.003541566Z
updated_at: 2026-11-29T20:58:15.42792458Z
done_at: 2026-11-29T20:58:15.420047733Z
---
Review 2026-11-29 sections 5.3, 4.1 D1, 4.2 D5, order item 3. ambient.ds:598-657 and bodied.ds:90 build lists with out = out.concat([(x)]) per element (zip 5000x5000 38.5s, enumerate 20k 6.2s); pad_left/pad_right ambient.ds:373-395 rebuild strings per char. Switch to amortized push / builder style. D1: hex on i64::MIN overflows the -n in ambient.ds:351-353; format without negation overflow. D5: flow.rs:263-268 still says the stdlib traits arrive at M3; replace with current guidance for both hit sites.
Landed on lane/rev-std (cfb519a4, d74b8064): take/drop/enumerate/scan/zip answer through amortized push with zip restructured to a linear positional walk over match remainder narrowing; pad_left/right double the fill and trim by substring. mono() probes on one debug build: enumerate(20000) 7.9s to 46ms, take 3.1s to 49ms, drop 3.1s to 50ms, zip(5000x5000) 42.0s to 17ms, scan 3.1s to 60ms, pad_left(30000) 267ms to 0.13ms. hex walks the negative half without negation, total over i64::MIN; reference.md re-dumped through ds doc. The not-iterable diagnostic names the current walk with a negative-golden pin. Affected suite 1155/1155.