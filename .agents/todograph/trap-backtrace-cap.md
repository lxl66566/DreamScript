---
id: trap-backtrace-cap
description: "Trap backtraces are unbounded: a depth-131072 overflow emitted 131065 lines (6.4 MB), burying program output. Cap frames with an elision marker"
status: in_progress
priority: 2
type: task
tags: [vm, diag]
assignee: lane-polish
created_at: 2026-12-10T20:31:55.602653186Z
updated_at: 2026-12-10T20:33:27.519399661Z
---
Review finding #19 (lane overflow probe): a depth-131072 overflow produced 131,065 backtrace lines totalling 6.4 MB, burying the program output. The diagnostic renderer already owns excerpt capping with a truncation marker (diagaudit2 landed it); the trap report's frame list needs the same head/tail bound with an elided count. P2.
