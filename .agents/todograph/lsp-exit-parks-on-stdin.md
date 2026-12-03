---
id: lsp-exit-parks-on-stdin
description: "`ds lsp` stays alive after shutdown+exit until stdin EOF (tower-lsp's read loop), so a client holding the pipe open waits on a dead server"
status: open
priority: 3
type: task
tags: [lsp, lifecycle]
assignee: unassigned
created_at: 2026-12-03T10:59:10.000000000Z
updated_at: 2026-12-03T10:59:10.000000000Z
---
Probed over stdio against a real `ds lsp` child: `initialize`, `initialized`, `didOpen`, `shutdown` (no params) then `exit` answers `shutdown` with `result: null`, and the process is still alive after the `exit` notification (forked child, `poll()` none after 500ms; it returns only once the client closes the pipe). tower-lsp 0.20's `transport::serve` read loop returns only when `framed_stdin.next()` ends, and its `State::Exited` transition is only read by `poll_ready` on the *next* message, so the `join!` never completes while stdin stays open. The frame guard inherits the same park (its read half awaits the next frame). Editors that close the child's stdin exit cleanly; a client that reuses or keeps the pipe sees a server that answered its last request and never terminates. A local fix needs the guard's read half to notice `exit` and EOF the server's read end; a bare `serve_with` change cannot see the notification without parsing bodies, which the guard already does.
