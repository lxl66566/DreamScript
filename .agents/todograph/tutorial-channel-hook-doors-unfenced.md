---
id: tutorial-channel-hook-doors-unfenced
description: The tutorial's channel hook-fact doors outside delivery are prose with no fence; pin them when a cancellation example lands
status: done
priority: 3
type: task
tags: [docs, tutorial]
created_at: 2026-12-04T11:35:42.846998588Z
updated_at: 2026-12-12T19:44:12.862293375Z
done_at: 2026-12-12T19:44:12.862293375Z
---
The tutorial's channel hook-fact sentence lists four fire doors for a deinit-carrying payload (the delivery, the never-delivered channel's death, a cut or deadline-cut sender, and the teardown drain), and its fence pins the delivery alone.

The other three need a parked send whose channel dies before a receive, a cancelled sender, and a frame torn down mid-wait. Each is its own concurrency composition, and the section keeps one fence per shape.

Pin the channel-death and cut-sender doors when the concurrency section grows a cancellation example. The delivery door stays pinned by the channel fence.

2026-12-12 (lane-triggers): the close face's own doors are fenced now: the tutorial's close section pins the drain-then-closed hand-off (a deinit-carrying buffered element crossing to the taking recv after the close, its hook fact firing at the take) and the send-after-close refusal (a `ts refuses` fence trapping ChanClosed, the staged payload's hook firing at the refusal); the golden's concurrency keys re-pinned through the gate. The two original doors stay open on the card's own condition: the channel-death and cut-sender doors are cancellation compositions (a parked send whose channel dies, a sender cut at its park), so they wait for the cancellation example the concurrency section does not carry yet. Released back to open for whoever lands that example; the delivery door stays pinned by the freed fence.the close-face doors are fenced; the channel-death and cut-sender doors wait for the cancellation example