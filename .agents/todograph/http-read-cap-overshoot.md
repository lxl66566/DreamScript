---
id: http-read-cap-overshoot
description: "The http head/line caps check after the recv: one 8 KiB read past the 64 KiB cap still frames"
status: in_progress
priority: 2
type: task
tags: [net, std]
assignee: r16std
created_at: 2026-12-12T20:17:41.615799762Z
updated_at: 2026-12-12T20:20:55.974593181Z
---
Fresh-eyes review (lane r15-review, 2026-12-13) P2 contract drift: `http_read_head_bytes` and `http_read_line` check the 64 KiB cap AFTER the recv, so a head or line one 8 KiB read past the cap still frames (buf.len() can reach ~72 KiB before the check sees `> 65536`), against the header's "a head past 64 KiB ends the connection". Bounded either way, no DoS. Fix sketch: bound each read by the remaining budget (`recv_bytes_deadline(h, deadline, 65536 - buf.len())` if the native accepts a smaller max) so buf never exceeds 64 KiB, keeping the terminator check first. Pins to touch when fixed: a new boundary pin at exactly 65536 bytes beside the existing http_server_run framing pins.
