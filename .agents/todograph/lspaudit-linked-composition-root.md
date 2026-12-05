---
id: lspaudit-linked-composition-root
description: The linked session composes only documents beside the file; a run composes every member below the root, so nested members go unknown
status: done
priority: 2
type: task
tags: [audit, lsp]
assignee: lane-r1-lspfix
created_at: 2026-12-04T22:53:20.43125703Z
updated_at: 2026-12-04T23:16:47.732337456Z
done_at: 2026-12-04T23:16:47.732337456Z
---
The linked composition's member-set audit, on the lane's base (main 05c78ed8):

- The session composes its linked package from the held documents directly beside the hovered one: the linking cache's root is the document's parent directory (`crates/ds-lsp/src/session.rs:423-425`), and `import_graph` filters the held members by `held.parent() == root` (`crates/ds-lsp/src/session.rs:556,566`).
- A run of the same graph composes every member below the entry's directory: `root_members` walks `walk_sources` recursively, dot-dirs aside (`crates/ds-cli/src/package.rs:816-818,873`). So for a package holding a member in a subdirectory, the editor's linked resolution is narrower than the run's: a nested member's `pub` names stay unknown to the root files' link pass (unknown-name diagnostics a run never answers), and the nested document itself links under its own parent as a separate root.
- The manifest-beside probe every verb keys (`reads_as_script`, `crates/ds-lsp/src/session.rs:636-641`) already names the natural composition root: the manifest's directory. Its members are then every held document below it — the open-file subset of the run's walk, the documented one-package-is-the-open-documents boundary.

Next slice: rule the composition key (the manifest's directory when one stands beside the document, the file's parent otherwise), admit every held document below it, and pin a nested-member package test beside the existing link-pass tests.

Landed 2026-12-05 (lane/r1-lspfix, commit at lane head): the linked composition admits every held document below the root through `walked_member` (`crates/ds-lsp/src/session.rs`) — the open-file subset of the run's walk, its refusals holding (a dot-prefixed name at every depth, the root's `tests/` directory) — so a nested member's import row keys the root file's unit graph and the nested document composes its below-root siblings. No `.dsi` format change and no serving-side edit: the provider already walks the session's shipped trees and records each member's registered path. Investigation nuance worth keeping: the package namespace already registers every held document (the expanded trees ride the whole member list), so the composition member set gates the import rows' binding and the unit's link order — exactly where a run's composition and the session's must agree — not name registration itself.
Ruled 2026-12-05 by the machine (lane-r1-lspfix, implementation shapes): the composition key is the manifest's directory when one stands beside the document and the file's parent otherwise — the manifest lives beside the document, so both readings answer the parent, and the cache key stays the parent with that rule stated at the site; a parentless path keeps its former reading (only parentless held documents admit).
Pinned by `the_linked_composition_admits_nested_members` and `a_nested_member_composes_its_siblings` (both fail on the pre-fix beside-only filter: the unit graph stays empty and the session never links).