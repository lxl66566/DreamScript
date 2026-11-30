---
id: rev-vm-robust
description: "B2+B3+B5: combinator reentry Rust-stack guard, CALLT cancel/deadline blind spot, BrokenPipe silent exit"
status: done
priority: 1
type: task
tags: [review, correctness]
assignee: lane-c
created_at: 2026-11-29T20:34:53.993943381Z
updated_at: 2026-11-29T21:21:11.136065715Z
done_at: 2026-11-29T21:09:21.871790939Z
---
Review 2026-11-29 sections 4.1 B2/B3/B5, order item 2 and 3. B2: crates/ds-vm/src/vm/host.rs:91 call_hosted_in recurses without a Rust-stack guard; deep combinator nesting aborts the process instead of answering a structured Trap. B3: OP_CALLT transfers skip the cancellation observation and the race deadline poll (execute.rs, poll only at t <= pc.0), so nursery cancel and timeout never cut a tail-recursive loop; respect the fuel-quanta wording that one quanta bounds cut latency. B5: print/println map any write failure to Trap::OutputWrite; ErrorKind::BrokenPipe should exit 0 silently for the `ds run x.ds | head` filter convention.
Landed 21ecdd99 (lane/rev-vm, d4c52efb rebased): B2 reentry guard answers Trap::ReentryOverflow past depth 40 with deinit firing on unwind; B3 puts the shared fuel_tick and poll_race_deadline plus cancel observation on the OP_CALLT transfer so one quanta bounds cut latency; B5 maps ErrorKind::BrokenPipe on OutputWrite to a silent exit 0 at the single run-report point. Affected suite 1201/1201; Ir gate kernels verified CALLT-free and reentry-free so the 0.1% gate stands. Adjudications on the report: the CALLTG generic-dispatch transfer arms carry the same blind spot and get the same observation on this branch as a follow-up; fork-pool worker stacks (opt-in, default off) get their stack_size raised to the main-thread budget so the guard bound holds there; ds test broken-pipe stdout answering 0 for that entry is kept, the runner's own verdict is the contract. Residuals noted: sequential drive cannot raise a sibling cancel mid-spin, the flag must stand before the spinner's drive starts.Follow-up landed (afeb59bb): the observation is one tail_transfer_observation! macro expanding at the OP_CALLT arm and both OP_CALLTG arms (evidence-chain and trait-site); source loops empirically ride the trait-site arm and chained dispatch provably terminates into the observed transfers, recorded in pitfalls. Fork-pool worker stacks skipped with reason: youpipe 0.10 offers no stack_size knob and RUST_MIN_STACK is a process-global host policy, so the residual opt-in edge rides item 45's pooled-combinator admission round. 1204/1204.