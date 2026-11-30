---
id: rev-vm-robust
description: "B2+B3+B5: combinator reentry Rust-stack guard, CALLT cancel/deadline blind spot, BrokenPipe silent exit"
status: open
priority: 1
type: task
tags: [review, correctness]
assignee: lane-c
created_at: 2026-11-29T20:34:53.993943381Z
updated_at: 2026-11-29T20:34:53.993943381Z
---
Review 2026-11-29 sections 4.1 B2/B3/B5, order item 2 and 3. B2: crates/ds-vm/src/vm/host.rs:91 call_hosted_in recurses without a Rust-stack guard; deep combinator nesting aborts the process instead of answering a structured Trap. B3: OP_CALLT transfers skip the cancellation observation and the race deadline poll (execute.rs, poll only at t <= pc.0), so nursery cancel and timeout never cut a tail-recursive loop; respect the fuel-quanta wording that one quanta bounds cut latency. B5: print/println map any write failure to Trap::OutputWrite; ErrorKind::BrokenPipe should exit 0 silently for the `ds run x.ds | head` filter convention.
