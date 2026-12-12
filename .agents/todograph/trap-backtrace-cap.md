---
id: trap-backtrace-cap
description: "Trap backtraces are unbounded: a depth-131072 overflow emitted 131065 lines (6.4 MB), burying program output. Cap frames with an elision marker"
status: done
priority: 2
type: task
tags: [vm, diag]
assignee: lane-polish
created_at: 2026-12-10T20:31:55.602653186Z
updated_at: 2026-12-10T21:28:46.767476098Z
done_at: 2026-12-10T21:28:29.438684695Z
---
Review finding #19 (lane overflow probe): a depth-131072 overflow produced 131,065 backtrace lines totalling 6.4 MB, burying the program output. The diagnostic renderer already owns excerpt capping with a truncation marker (diagaudit2 landed it); the trap report's frame list needs the same head/tail bound with an elided count. P2.
Landed on lane/r12-polish (commit 0ebe0e05, rebased onto b5406aee): the cap is on rendering, not collection. ds-cli's trap_error renders the innermost 16 and outermost 8 frames (innermost-first reading order) with one line naming the omitted count; a debugger's Vm::backtrace keeps every frame and ds-vm is untouched. A depth-1000000 overflow renders 27 lines (the review probe's depth-131072 trap emitted 131065); a shallow trap still names every frame with no marker. Pinned in crates/ds-cli/tests/backtrace_cap.rs (bounded shape, stated omitted count over 100000, and the no-elision shallow face).