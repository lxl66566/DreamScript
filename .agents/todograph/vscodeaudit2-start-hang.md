---
id: vscodeaudit2-start-hang
description: "A ds lsp that spawns but never answers initialize leaves the client waiting: start() carries no bound and the extension reports only a rejected start"
status: done
priority: 2
type: task
tags: [editors, vscode]
created_at: 2026-12-04T09:33:52.843511568Z
assignee: lane-vscode
updated_at: 2026-12-04T13:08:55.020651046Z
done_at: 2026-12-04T13:08:55.020651046Z
---
Found by the vscodeaudit fresh-eyes lane. `LanguageClient.start()` awaits `connection.initialize` with no timeout, and the extension's only failure door is the promise rejection (`src/extension.ts`), so a binary that reads stdin and never answers — a wrapper script, a mismatched `dreamscript.serverPath`, a server blocked on its own lock — leaves the initialization progress notification up and no message behind it. A crash after a successful handshake is a different case and the client handles it (it restarts, then reports after five crashes in three minutes).

Proposed slice: bound the first start with a timer that surfaces a warning naming the output channel and the spawned command while leaving the client pending, or decide the bound belongs in the client's `initializationFailedHandler` retry contract.

Done on lane/vscode: `editors/vscode/src/startup.ts` bounds the first start at 10 s and reports the first hang or rejection through `vscode.window.showErrorMessage`, naming the spawned command line and the `DreamScript` output channel while leaving the client pending; `extension.ts` wires it, `startup.test.ts` pins the silent, resolved, rejected, and late-rejection paths with a fake client under fake timers, and the README states the bound.
