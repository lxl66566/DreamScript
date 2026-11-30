---
id: vscode-extension
description: "VSCode extension: LSP client over ds lsp, language config, grammar, run/dev/repl/test commands"
status: done
priority: 2
type: task
assignee: pi-main
created_at: 2026-11-30T15:38:46.97526054Z
updated_at: 2026-11-30T15:50:10.944516293Z
done_at: 2026-11-30T15:44:53.006240869Z
---
# VSCode extension for DreamScript

Scope: an LSP-client extension spawning `ds lsp` over stdio, with language configuration, a first-cut TextMate grammar, and terminal commands (`ds run`/`dev`/`repl`/`test`). No webview (ruled by author: first slice has no UI purpose).

Location: `editors/vscode/` (outside `crates/` per author instruction), inheriting the engineering chain of `../my-solid-template`: pnpm, oxlint + eslint (type-aware, import-purity), oxfmt, vitest, tsc strict. No SolidJS/Vite/UnoCSS, no git hooks (parent repo owns hooks).

## Current state

- Scaffold created; server resolution + command helpers + grammar + language config.

## Next slice

- pnpm install, verify (fmt/lint/check/test), build, package.

## History

- 2026-11-30: landed. Extension skeleton in `editors/vscode/` — LSP client (vscode-languageclient 12) spawning the `ds lsp` binary, first-cut TextMate grammar + language configuration, four terminal commands (run/dev/repl/test), server-path resolution with PATH diagnostics. Toolchain per house template (pnpm 12, oxlint + type-aware eslint + oxfmt + vitest), no webview, no git hooks (parent repo owns them). Verified: fmt/lint/tsc/vitest green, esbuild bundle, vsce package (151 KB, `--no-dependencies` — vsce's `npm ls` walk does not understand pnpm layouts), and a raw stdio smoke against the live server (initialize, didOpen, semanticTokens/full, hover, shutdown).

Known follow-ups: grammar's raw-string hash counting relies on a begin/end backreference, serverPath config change needs a window reload, no marketplace publish yet.
- 2026-11-30 (2): packaging switched to vsce-pnpm (author ask; the closest npm name to `pnpm-vsce`). Caveats pinned: its lockfile parser reads single-document YAML only, and pnpm 12 lockfiles are two documents (a packageManagerDependencies preamble plus the main graph), so `--pnpm` dependency detection fails until upstream fixes it — `--no-dependencies` stays required and is correct for the bundle anyway; its default exclusion list is thinner than @vscode/vsce's (`.gitignore` leaked into the vsix until added to .vscodeignore); it has no `publish` subcommand, only `package`.
