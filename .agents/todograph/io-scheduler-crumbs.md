---
id: io-scheduler-crumbs
description: The ds test --threadpool-bridge flag over the shared SchedulerArgs, and the clap flatten for the thrice-repeated scheduler flag docs
status: done
priority: 3
type: task
tags: [M7, cli]
created_at: 2026-12-03T20:22:27.0532174Z
updated_at: 2026-12-04T00:00:00.000000000Z
---
Split from 79 (2026-12-04, arc-round bookkeeping). SchedulerArgs is already the shared flatten for run/repl/dev; the test runner never gained it. The flag docs are spelled out three times across the subcommands and should flatten once. Small, no runtime behavior change beyond the new opt-in.

## Landed (2026-12-04, lane schedcrumbs)
`TestArgs` gains `#[command(flatten)] scheduler: SchedulerArgs`, so the clap flag docs live once on SchedulerArgs for all four hosts (the card's "docs spelled three times" premise was already retired when the flatten struct landed; card 79's residual predates it — this card's part is `ds test` joining that one source, and scheduler.rs's module doc no longer claiming the re-entry installs neither ask). The re-entry installs through the shared path: `run::run_test_entry` takes `&SchedulerArgs` and calls `scheduler.install` (the raw `install_io_scheduler(platform, false)` call is gone), and the runner forwards `--threadpool-bridge`/`--multithread-executor` to every `ds test --run-one` child. Default-off is byte-identical to the old hard-coded ask (`SchedulerArgs::default()` arms neither). New pin `threadpool_bridge_run::the_test_runner_takes_the_flag` drives both flags through the runner and proves the child forwarding. Gates: `cargo clippy -p ds-cli --all-targets -- -D warnings` clean, fmt + tombi clean. `cargo nextest run -p ds-cli`: 700/800 pass with the diff and the 100-failure set is byte-identical to pristine 0563ec40 (stash-verified in the lane worktree) — a pre-existing environmental break on this host, every failure answering "the checked-in ambient/@std artifact does not verify" or "matches a fresh generation" (fresh-generation identity mismatch against the seated artifacts; rustc 1.102.0-nightly here — an artifact reseat or an identity-input fix belongs to a stdlib card, not this one). All runner, io_sched, net, shutdown, and scheduler-flag tests pass.
