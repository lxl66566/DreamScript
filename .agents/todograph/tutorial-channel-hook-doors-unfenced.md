---
id: tutorial-channel-hook-doors-unfenced
description: The tutorial's channel hook-fact doors outside delivery are prose with no fence; pin them when a cancellation example lands
status: open
priority: 3
type: task
tags: [docs, tutorial]
created_at: 2026-12-04T11:35:42.846998588Z
updated_at: 2026-12-04T11:35:42.846998588Z
---
The tutorial's channel hook-fact sentence lists four fire doors for a deinit-carrying payload (the delivery, the never-delivered channel's death, a cut or deadline-cut sender, and the teardown drain), and its fence pins the delivery alone.

The other three need a parked send whose channel dies before a receive, a cancelled sender, and a frame torn down mid-wait. Each is its own concurrency composition, and the section keeps one fence per shape.

Pin the channel-death and cut-sender doors when the concurrency section grows a cancellation example. The delivery door stays pinned by the channel fence.
