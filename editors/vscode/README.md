# DreamScript for Visual Studio Code

Language support for DreamScript, delivered by the `ds lsp` language server over stdio: hover, completion, go-to-definition, references, rename, document and on-type formatting, semantic tokens, and diagnostics.

No webview: the extension's surface is the language client plus four terminal commands.

## Requirements

The `ds` binary (from the DreamScript repository) on `PATH`, or the `dreamscript.serverPath` setting pointing at it. The path is resolved once at activation; after changing the setting, reload the window. The first start is bounded at ten seconds: a server that spawns but never answers `initialize` raises an error naming the configured command and the `DreamScript` output channel, while the client stays pending.

## Commands

- `DreamScript: Run File` — `ds run <active .ds file>` in a shared terminal.
- `DreamScript: Dev File` — `ds dev --hot <active .ds file>` (watch, recompile, swap).
- `DreamScript: Start REPL` — `ds repl` in the first workspace folder.
- `DreamScript: Run Package Tests` — `ds test .` in the first workspace folder.

## Development

```sh
pnpm install
pnpm verify   # fmt:check + lint + tsc + vitest
pnpm build    # esbuild bundle to dist/extension.cjs
pnpm watch    # rebuild on change
pnpm package  # vsce-pnpm package -> dreamscript-vscode-<version>.vsix
```

Packaging uses [vsce-pnpm](https://www.npmjs.com/package/vsce-pnpm), a vsce fork with pnpm-aware dependency detection. `--no-dependencies` is still required today: its lockfile parser cannot read pnpm 12's two-document lockfile, and the esbuild bundle means the vsix has no runtime `node_modules` to verify anyway.

Install a packaged `.vsix` with `code --install-extension <file>` (or the Extensions view's `Install from VSIX`). Press F5 in the editor to run the extension in an Extension Development Host.

## Syntax highlighting

Two tiers. While the `ds lsp` server runs, its semantic tokens own the colors: methods, locals, fields, enum cases, builtin type spellings (`int`, `string`, ...), all resolved from the live analysis. The TextMate grammar is the fallback — for server-less sessions and for the spans the server deliberately leaves plain — and is pinned by a real tokenization test (the oniguruma engine VS Code itself runs). It colors member calls after a dot, embeds full expression highlighting inside `${...}` interpolation holes, and colors simple `$x` holes.

If colors look flat while the server runs, check `editor.semanticHighlighting.enabled`: some themes disable semantic highlighting, and setting it to `true` restores the server's tier.
