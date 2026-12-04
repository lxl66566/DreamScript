---
id: lsp-session-multi-root
description: "A session over two package roots shares one namespace: the link pass binds one directory while the resolve reads every open document"
status: open
priority: 3
type: task
assignee: "yes"
created_at: 2026-12-04T07:50:53.593902453Z
updated_at: 2026-12-04T07:50:53.593902453Z
---
One session is one package namespace over every open document: two documents from different package roots report each other's names as duplicates, and `Session::import_graph` binds the link pass over the request document's own directory while the resolve and check queries read `PackageId::new(0)` (every open document), so a cross-root session answers a mixed model. Documented as the one-package boundary, but the mixed grain is the part no ruling names.

Direction: key the package grain per root (a `PackageId` per directory, the link cache already keys by root) or restrict the session to one root and answer the others package-free.

Cost: the package queries take an id the session must mint per root; the editor side is unaffected.
