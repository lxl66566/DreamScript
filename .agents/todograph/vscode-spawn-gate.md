---
id: vscode-spawn-gate
description: "Nothing in the editors/vscode verify chain spawns ds, so a server description the client turns into `ds lsp --stdio` stayed green while activation could not start the server"
status: open
priority: 2
type: decision
tags: [editors, vscode, ci]
created_at: 2026-12-05T14:46:59.533349410Z
updated_at: 2026-12-05T14:46:59.533349410Z
---
Found by the vscodeaudit fresh-eyes lane. `editors/vscode/package.json` routes its whole gate through `vitest` over pure Node modules (`server.ts`, `startup.ts`, `commands.ts`) plus the oniguruma grammar test; nothing crosses the process boundary, and the `vscode` CI job installs node alone with no Rust toolchain (`.github/workflows/ci.yml:245`). The client's server description shipped as `{ command, args, transport: TransportKind.stdio }`, and `vscode-languageclient` appends `--stdio` to an `Executable` that names the stdio transport, which `ds lsp` refuses as an unexpected argument (`ds lsp --stdio` exits 2) — activation could not start the server for any user while `pnpm verify` stayed green. The description is now pinned pure (`serverLaunch` in `editors/vscode/src/server.test.ts`) and names no transport.

The gap that let this ship is the gate's shape: no test spawns a binary, and the editor's contract with `ds` lives entirely in argv and stdio. Options: a vitest case that spawns a stub executable through the real language client (needs a `vscode` module stub the suite does not have today), a smoke test that runs the built extension host path against a released `ds` (the vscode job would need the binary, from a release asset or a Rust build), or a committed contract test that asserts the client's own `Executable`-to-argv behavior for the description the extension builds.
