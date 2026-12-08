---
id: lsp-frame-garbage-buffer
description: "The frame guard's buffer cap only runs in the boundary-less wait arm: header blocks that complete but name no Content-Length grow the buffer without bound"
status: done
priority: 3
type: task
tags: [lsp, robustness, fuzz]
assignee: lane-lsp-frame
created_at: 2026-12-05T14:45:00Z
updated_at: 2026-12-05T22:18:56.121403152Z
done_at: 2026-12-05T22:18:56.121403152Z
---
Found 2026-12-05 in the r4 LSP audit lane. The guard's garbage cap is enforced in one arm only: `Step::Wait` clears a stretch past `GARBAGE_CAP` whose bytes name no frame start (`crates/ds-lsp/src/frame.rs:145-155`, the cap constant at `:83`). A stretch whose header block parses `Complete` but whose headers name no `Content-Length` answers `Step::Bad { resync: 0 }` (`decode_headers` returns `None` at `:265-276`, `resync_point` answers 0 at `:300-306`), and the `Step::Bad` arm (`:132-144`) only sends its one reply and calls `fill` again. A client streaming blocks like `X: y\r\n\r\n` therefore appends to the `BytesMut` forever with one `-32700` reply per read burst and no cap: the guard's own doc claims "a flood of boundary-less garbage ends by policy instead of growing without bound", and this is garbage with boundaries but no frame.

Fix shape: give the cap decision one seam both arms read — e.g. a `garbage` predicate over `(buf, resync, answered)` that drops through the first boundary (or clears) once the buffer passes `GARBAGE_CAP` — and pin it by factoring that decision out of the async `reads` loop; the observable output is identical (the next valid frame still resyncs), so the pin has to be over the factored cap decision rather than a wire assertion.

Landed 2026-12-06 (lane-lsp-frame; ruling machine 2026-12-06: the cap guards the buffer, not an arm): the cap decision is one seam both buffering arms read — `garbage(&buf)` (`buf.len() > GARBAGE_CAP && resync_point(buf, 0) == 0`), factored out of the async `reads` loop and applied on the buffer-growth path after the match — so the `Step::Bad { resync: 0 }` arm (a header block completing with no usable `Content-Length`) stops buffering at the cap like the boundary-less wait, and a breach answers exactly what the wait arm's cap path answered: clear the buffer, reset `answered`, one `-32700` reply, the next valid frame still resyncing. Pinned over the factored decision in `frame.rs::tests` (header-block flood past the cap, boundary-less stretch past the cap, under the cap, past the cap naming a frame start) and on the wire through the fuzz mirror harness (`a_header_flood_without_a_length_ends_at_the_cap_and_the_next_frame_answers` in `crates/ds-lsp/tests/fuzz_lsp_frame.rs`): one cap-width of `X: y` blocks plus slack answers the stretch refusal, one breach refusal, and the tail stretch's refusal — the unfixed guard answers 1 and grows past the cap — then the next real frame resyncs to its answer. Affected targets green at the tip: frame::tests, fuzz_lsp_frame, malformed_frame (17 passed, nextest -j 4).
