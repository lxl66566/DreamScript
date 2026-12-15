---
id: test-runner-group-kill
description: the ds test budget kill SIGKILLs only the re-entry child; a wedged test's own OS children survive the timeout as orphans
status: done
priority: 2
type: task
tags: [ds-cli, test]
assignee: r16proc
created_at: 2026-12-12T21:20:54.073831173Z
updated_at: 2026-12-12T21:52:45.240786311Z
done_at: 2026-12-12T21:52:45.240786311Z
---
Found by lane r16-cli (2026-12-13) reviewing `run_under_budget` (`crates/ds-cli/src/test.rs`). The per-test budget kills the `ds test --run-one` child with a bare `child.kill()` (SIGKILL/TerminateProcess) — correct for the re-entry itself, but the re-entry's own program may have spawned OS children through the process surface. On a graceful exit the VM's drop runs the sink's kill-and-reap (the proc contract), but SIGKILL runs no drops: every child the wedged test spawned survives the timeout as an orphan. The drain threads still EOF cleanly and the runner's verdict is right; the leak is the test program's own subprocess tree.
Fix direction: spawn the re-entry in its own process group (`CommandExt::process_group(0)` on unix, matching the workspace's no-libc-crate OS-symbols precedent for the `killpg` declaration) and kill the group on the budget path; Windows can ride `CREATE_NEW_PROCESS_GROUP` + taskkill tree or stay documented as the known gap. Alternative: accept and document — the wedged test's children leak by design of the SIGKILL budget.
Pin sketch: a test entry that spawns a long sleeper and then parks forever; assert no orphan of the sleeper's command line survives one budget past the kill.
Ruling (machine-made, 2026-12-13, lane r16-proc): the group kill landed per the sketch - the re-entry spawns with process_group(0) on unix and the budget path killpgs SIGKILL the group (killpg declared as the OS's own symbol, the shutdown.rs no-libc-crate extern precedent). The windows answer: taskkill /T /F is the tree spelling (it walks the pid tree from a snapshot, so CREATE_NEW_PROCESS_GROUP plays no part), TerminateProcess the fallback when taskkill refuses or is absent - the documented residual being the snapshot-race grandchild, the same escape a setsid or double-fork grandchild owns on unix. The group seat also moves the re-entry outside the terminal group, so a Ctrl-C to the runner no longer reaches it: the runner now carries the door itself - a signal standing cuts the poll loop, kills the running group, prints the interrupted verdict beside the fence, and answers the die split's exit code before the summary (no summary stands in for the tests never run). Pins (test_cmd group_kill, linux): the budget cut and the door cut over a wedged fixture whose proc face spawned a marker-writing sleeper - both verdicts land and the sleeper's /proc entry is gone, and both red on the unfixed tree (the budget one on the orphan's survival past its bound).
