---
id: vscodeaudit2-folding-server-tier
description: "No foldingRangeProvider in ds-lsp, so DreamScript folding falls back to indentation and nobody serves ## sections or block bodies"
status: done
priority: 3
type: task
tags: [editors, lsp]
assignee: lane-folding
created_at: 2026-12-04T09:33:55.096510209Z
updated_at: 2026-12-04T13:15:48.437304073Z
done_at: 2026-12-04T13:15:48.437304073Z
---
Found by the vscodeaudit fresh-eyes lane against the live handshake: `ds lsp`'s initialize answers hover, definition, references, prepare-rename, completion, signature help, document symbols, document formatting, on-type formatting and whole-document semantic tokens, and no folding range provider. The extension's `language-configuration.json` carries indentation rules only, so VS Code folds by indentation: a `##` separator section, a `{` body and a braced struct member list fold only where the raw indent happens to agree. The fix lives in `crates/ds-lsp` (a `DocumentSymbolKind`-shaped range answer over the parse tree's bodies and separator sections) beside a grammar-side alternative.

Landed: `textDocument/foldingRange` answers line ranges over each braced body, each braced member list (struct, trait, impl, enum case, tag payload), and each `##` separator section; the `##` sections carry the `region` kind. The VS Code extension needs no change, and its `indentationRules` stay the fallback for a client that ignores the capability.