---
id: tail-borrow-dispatch-tail
description: A runtime trait dispatch's CALLTG tail still stages a borrowed deinit-carrying argument through the transfer form; in-place covers Local/Foreign/Bound only
status: open
priority: 2
type: task
tags: [lowering]
created_at: 2026-12-11T03:47:53.398381764Z
updated_at: 2026-12-11T03:47:53.398381764Z
---
Residual of tail-borrow-refusal (lane-flow, 2026-12-11): the in-place routing for borrowed deinit-carrying tail arguments (CALL plus post-call flush plus return, the frame-exit claim firing after the callee reads the borrow) covers the Callee::Local/Foreign/Bound targets. A Callee::Evidence tail (the runtime trait dispatch) still lowers through the CALLTG transfer, which the old DS4009 gate never covered, so a dispatch tail with a borrowed deinit-carrying argument keeps the transfer's pre-read claim fire. No committed shape exercises it (a generic body's claims ride the ONE-body gates), so the seam is unmeasured, not pinned. The candidate fix is `borrowed_tail_arg` forcing an in-place CALLTG-plus-return form the dispatch tail stream can carry.
