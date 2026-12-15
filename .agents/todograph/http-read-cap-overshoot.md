---
id: http-read-cap-overshoot
description: "The http head/line caps check after the recv: one 8 KiB read past the 64 KiB cap still frames"
status: done
priority: 2
type: task
tags: [net, std]
assignee: r16std
created_at: 2026-12-12T20:17:41.615799762Z
updated_at: 2026-12-12T20:36:52.473815879Z
done_at: 2026-12-12T20:36:52.473815879Z
---
Fresh-eyes review (lane r15-review, 2026-12-13) P2 contract drift: `http_read_head_bytes` and `http_read_line` check the 64 KiB cap AFTER the recv, so a head or line one 8 KiB read past the cap still frames (buf.len() can reach ~72 KiB before the check sees `> 65536`), against the header's "a head past 64 KiB ends the connection". Bounded either way, no DoS. Fix sketch: bound each read by the remaining budget (`recv_bytes_deadline(h, deadline, 65536 - buf.len())` if the native accepts a smaller max) so buf never exceeds 64 KiB, keeping the terminator check first. Pins to touch when fixed: a new boundary pin at exactly 65536 bytes beside the existing http_server_run framing pins.

Landed (2026-12-13, lane r16-stdfix, machine ruling recorded): the overshoot had a native root cause — recv_bytes_deadline read its max_bytes from the nanos argument slot (recv_impl took args[1] for every caller), so every deadline read rode the 1 MiB NET_CAP clamp and no face-side budget ever bound a read. Fixed at both levels: fb544843 gives recv_impl the max word's index (the deadline twins pass slot 2, pinned by a net_io fixture asking 5 over 100 buffered bytes), and 666b10a1 makes the face's cap decide on the delimiter's own position (at+4/at+2 <= 65536 frames, one byte past ends the connection), checks before every read, and asks each read for the room the cap still has. Pins: the exact-boundary head frames and keep-alives, a head one byte past ends the stream, a single chunk size line past the cap ends it. Gates: ds-stdlib 41 (drift gates), ds-cli 186 (http_server_run + artifact/package gates), ds-vm net 45.