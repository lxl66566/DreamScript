---
id: lsp-import-row-completion
description: "LSP completion inside an import row answers the value/type scope (300 names); no import-link tier exists"
status: open
priority: 3
type: task
tags: [lsp, completion, imports]
assignee: unassigned
created_at: 2026-12-03T10:59:10.000000000Z
updated_at: 2026-12-03T10:59:10.000000000Z
---
Probed over stdio: at `import @std (` and at `import @std (str`, completion answers the ~300-name value scope (ambient members first), and at `import (` the same, so an import row offers the file's value and type names where only a link name and a member selection are legal. `Session::completion` has no import site: it dispatches member position, type position, and scope, and `completion::site`'s probe parses cover the item/member/body skeleton sites alone. What an import row should offer is the graph's package names (the manifest's `[deps]`, `ds.pkg` beside the document) plus `@std`'s module table for the reserved stem, then the selected package's export names for a `@pkg (` selection — the LSP's surface provider answers neither names nor the module table today, so the tier needs a link-name provider seam beside it.
