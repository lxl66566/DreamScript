---
id: lspaudit-definition-query-tier
description: Goto-definition and signature help read the package-free resolution; import-bound uses answer nothing where hover and rename serve the linked tier
status: done
priority: 2
type: task
tags: [audit, lsp]
assignee: lane-r1-lspfix
created_at: 2026-12-04T22:53:20.40226848Z
updated_at: 2026-12-04T23:16:47.731829177Z
done_at: 2026-12-04T23:16:47.731829177Z
---
Goto-definition's tier audit, on the lane's base (main 05c78ed8):

- `textDocument/definition` reads the package-free query resolution (`crates/ds-lsp/src/features.rs:842`), while hover, references, and rename read the session's linked bundle — the `Linking` doc names "diagnostics, hover, references, and rename" and omits definition (`crates/ds-lsp/src/session.rs:24`). Signature help reads the query resolution too (`crates/ds-lsp/src/signature.rs:74`).
- Consequence: on a use of a name a dependency package exports, hover answers the cached `.dsi` line and rename serves the cross-package edit set, but definition and signature help answer nothing — the resolution that binds the use is the linked one, and the query value records nothing there. A graphless session is unaffected (its linked resolution is the query value), so the answer silently depends on whether imports exist.
- The declaring location the definition answer needs is already served: `LinkedDeclaration`'s path and byte span (`crates/ds-lsp/src/lib.rs:226-232`), and the cross-package rename seam proves the session can address a member file no document carries (`served_edit`, `crates/ds-lsp/src/features.rs:1355`).

Next slice: rule which resolution definition and signature help read (the linked one, for consistency with their siblings) and whether definition synthesizes a location for a served declaring fact outside the open documents; pin both with a linked-session test.

Landed 2026-12-05 (lane/r1-lspfix): definition and signature help read the session's linked resolution — the same bundle hover, references, and rename read, the query value staying the graphless session's answer through the shared `Linking` — and a use the resolution leaves unnamed answers the served `.dsi` tier: definition synthesizes the `LinkedDeclaration` member location (the served span verified against the declaring file's own text, the discipline `served_edit` already ran, extracted as `served_location`), and signature help renders the served signature line with its `///` run as a face with no parameter entries and no active slot. No `.dsi` format change: the served facts (`signatures`, `docs`, `declarations`) already carry everything.
Ruled 2026-12-05 by the machine (lane-r1-lspfix, implementation shapes): the resolution's own locations answer first and the served declaring fact fills in only behind an empty answer, mirroring the hover tier's ordering (a resolved name is never displaced by the linked tier); the signature face carries no parameter entries because the `.dsi` serves the rendered line, not the declaration's parameter list, and parsing the dep member for a richer face would re-render what the artifact already states — revisit only when a `.dsi` version bump some other change forces can carry a parameter fact.
Pinned by `definition_answers_a_linked_names_declaration` and `signature_help_answers_a_linked_names_face` (the linked-session shape: an import-bound use answers the served member location and the served face; a genuinely unknown name still answers nothing).