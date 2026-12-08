---
id: vscodeaudit2-serverpath-relative
description: A relative dreamscript.serverPath resolves against the extension host's working directory, not a workspace folder; the meaning needs a ruling
status: done
priority: 2
type: decision
tags: [editors, vscode]
assignee: lane-vscode-cluster
created_at: 2026-12-04T09:33:57.247485498Z
updated_at: 2026-12-05T21:54:32.670127898Z
done_at: 2026-12-05T21:54:32.670127898Z
---
Found by the vscodeaudit fresh-eyes lane. `resolveServer` checks an explicit spelling in place (`src/server.ts`), and the process whose cwd that check and the later spawn inherit is the extension host's — typically the app directory, never a workspace folder — so `dreamscript.serverPath: ./bin/ds` reports "not found" while the same relative path works from a terminal in the package. The setting's description promises only that an absolute or relative path "is used as-is".

Options: resolve a relative setting against the first workspace folder (and document it), refuse a relative spelling at activation with a message naming the requirement, or leave it as-is and say so in the setting's description. The README's resolve-once-at-activation sentence stays either way.

Evidence correction 2026-12-05 (vscodeaudit lane): the two steps do not share one cwd. The `accessSync` check runs on the extension host's, but `vscode-languageclient`'s `_getServerWorkingDir` spawns an `Executable` with `options.cwd || serverWorkingDir`, where the fallback is the first workspace folder (`workspaceFolders[0].uri.fsPath`) when one is open. A relative spelling is therefore checked against one directory and spawned in another; resolving it against the first workspace folder is what the spawn already does.

Machine ruling (2026-12-06): a relative dreamscript.serverPath resolves against the first workspace folder — the same directory the spawn's own fallback uses. Fix resolveServer in editors/vscode/src/server.ts so the existence check and the eventual spawn see the same absolute path; update the setting's description in package.json and the README's serverPath paragraph.