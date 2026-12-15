---
id: test-runner-group-kill
description: the ds test budget kill SIGKILLs only the re-entry child; a wedged test's own OS children survive the timeout as orphans
status: in_progress
priority: 2
type: task
tags: [ds-cli, test]
assignee: r16proc
created_at: 2026-12-12T21:20:54.073831173Z
updated_at: 2026-12-12T21:23:16.585496841Z
---
Found by lane r16-cli (2026-12-13) reviewing `run_under_budget` (`crates/ds-cli/src/test.rs`). The per-test budget kills the `ds test --run-one` child with a bare `child.kill()` (SIGKILL/TerminateProcess) — correct for the re-entry itself, but the re-entry's own program may have spawned OS children through the process surface. On a graceful exit the VM's drop runs the sink's kill-and-reap (the proc contract), but SIGKILL runs no drops: every child the wedged test spawned survives the timeout as an orphan. The drain threads still EOF cleanly and the runner's verdict is right; the leak is the test program's own subprocess tree.
Fix direction: spawn the re-entry in its own process group (`CommandExt::process_group(0)` on unix, matching the workspace's no-libc-crate OS-symbols precedent for the `killpg` declaration) and kill the group on the budget path; Windows can ride `CREATE_NEW_PROCESS_GROUP` + taskkill tree or stay documented as the known gap. Alternative: accept and document — the wedged test's children leak by design of the SIGKILL budget.
Pin sketch: a test entry that spawns a long sleeper and then parks forever; assert no orphan of the sleeper's command line survives one budget past the kill.
