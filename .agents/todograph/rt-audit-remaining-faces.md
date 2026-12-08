---
id: rt-audit-remaining-faces
description: "The rt audit's unfinished faces: word1/execute dispatch counting, claims directory derivation, chan/wait scheduling, forkpool host-shadow, JIT elision"
status: in_progress
priority: 3
type: task
tags: [rt, audit]
assignee: lane-rtfaces
created_at: 2026-12-07T03:16:32.501912417Z
updated_at: 2026-12-07T20:28:19.670302142Z
---
Current state: the lane/rtaud audit covered trial deletion, store/chan/arena death doors, intern pins, and the hooks/fires queues; it fixed the survivor mark polarity (the cycle pass now clears the mark on survivors, not garbage). No structural suspicion is open on those faces.
Next slice: the same-depth audit over the faces the lane never reached. The 2026-12-07 lane summary lists them: the per-arm counting pairs of vm/word1 and the execute dispatch, the claims.rs directory/staging-run derivation details, the full chan/wait scheduling state machine, the forkpool batch ride's host-shadow path, and the JIT elision seams. A valgrind/miri leg is out of scope per the brief.