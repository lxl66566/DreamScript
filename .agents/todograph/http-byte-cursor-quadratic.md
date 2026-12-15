---
id: http-byte-cursor-quadratic
description: "The http server's byte cursor grows by whole-buffer concat per 8 KiB read: quadratic at the 4 MiB body cap"
status: in_progress
priority: 2
type: task
tags: [net, std, perf]
assignee: r16std
created_at: 2026-12-12T20:17:41.466793015Z
updated_at: 2026-12-12T20:20:55.975137965Z
---
Fresh-eyes review (lane r15-review, 2026-12-13) P2 perf: the @std http server's request byte cursor grows by a whole-buffer concat per 8 KiB read — `http_drain_body` and `http_take_bytes` rebuild `buf.concat(got)` at every recursion level and recurse one frame per 8 KiB (a 4 MiB upload copies ~1 GB and stacks ~512 frames before the single O(n) split), and every split (`http_span_of`, `http_take_bytes`, `http_split_head`) re-copies through `byte_list(buf).take/drop`. Functional and bounded (the 4 MiB cap ends every loop), just quadratic at the face's own body cap. Fix sketch: grow the accumulator amortized in place (or serve the split from the read chunk directly), and read chunks sized to the remaining want so the recursion depth collapses to one. Cross-link: the landing that framed the cursor is e1fd4b9a (chunked upload decoding); the same cursor shape serves `http_read_head_bytes` and `http_read_line`.
