---
id: vscode-shared-terminal
description: One shared DreamScript terminal is reused by all four commands, so a running repl or dev watch receives the next command line as its own stdin
status: done
priority: 3
type: task
tags: [editors, vscode]
assignee: lane-vscode-cluster
created_at: 2026-12-05T14:46:59.53334941Z
updated_at: 2026-12-05T21:54:32.670319493Z
done_at: 2026-12-05T21:54:32.670319493Z
---
Found by the vscodeaudit fresh-eyes lane. `registerTerminalCommands` keeps one terminal in a module-scope variable, creates it on the first command with the first workspace folder as cwd, and reuses it for every later command (`editors/vscode/src/extension.ts:74-97`). Two of the commands leave a foreground process running in that terminal: `dreamscript.dev` sends `ds dev --hot <file>` and `dreamscript.repl` sends `ds repl`. The next command's line is written to that process's stdin, not to a shell prompt, so Run File during a dev watch queues the line until the watcher exits, and Run File after Start REPL feeds `ds run <file>` to the REPL as DreamScript input. The reused cwd also pins `ds test .` to the folder the terminal was created in.

Options: one terminal per command spelling (repl and dev get their own named terminals), a fresh terminal per invocation (the cwd then follows the workspace at the moment of the command), or keep the reuse and refuse a command while the DreamScript terminal's process is alive. The README's "in a shared terminal" sentence and the "first workspace folder" spelling describe the current behavior and move with the ruling.
Machine ruling (2026-12-06): dedicated named terminals for the two foreground commands — repl writes to a DreamScript REPL terminal, dev to a DreamScript Dev terminal; run/test keep the shared DreamScript terminal. Implement in editors/vscode/src/extension.ts (replace the single module-scope terminal with per-kind reuse), update README and the commands tests.