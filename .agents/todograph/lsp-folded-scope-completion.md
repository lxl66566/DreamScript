---
id: lsp-folded-scope-completion
description: "In-fold scope completion misses the folded locals: the scope walk slices checker frames and the synthesized frame carries the fold's empty span"
status: open
priority: 3
type: task
deps: [check-entry-reading-parity]
tags: [M7, lsp, completion]
created_at: 2026-12-02T22:41:43.010460657Z
updated_at: 2026-12-02T22:41:43.010460657Z
---
Residual from the LSP registration keying round (2026-12-03, lane ce round 2): with the reading keyed, a bare script's synthesized binding is now visible to the editor's span-keyed walks at the branch level (the walker descends folded statements), but the SCOPE answer still misses the folded locals — ds_check::scope frames slice by span and the synthesized frame carries the fold's empty span, so completions inside a bare script's folded body lack the script's own top-level bindings.

Next slice: either carry real spans through the fold (ds-parse giving the synthesized entry a span that names the statements it folded) or teach the scope walk to slice the folded binding table directly; pin completion inside a bare script's body answering the script's top-level names; the completion smoke's scope-names leg already stages the manifest its expectation assumes.