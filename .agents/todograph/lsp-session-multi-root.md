---
id: lsp-session-multi-root
description: "Decision: one session's package grain over two package roots (a PackageId per root, or one root owning the vocabulary)"
status: open
priority: 3
type: decision
assignee: "yes"
created_at: 2026-12-04T07:50:53.593902453Z
updated_at: 2026-12-04T08:56:35.96476795Z
---
## Question

What package grain does one LSP session carry? The session is documented as one package namespace over every open document, but the mixed grain is the part no ruling names: `Session::import_graph` binds the link pass over the request document's own directory while the resolve and check queries read `PackageId::new(0)` — every open document. Two documents from different package roots therefore report each other's names as duplicates, and a dependency surface binds for one root's request while the analysis it feeds is built over both roots' trees.

## Facts

The document table, the ambient registration, and every feature answer ride one `Session`; `PackageId::new(0)` is the only package id the queries are asked for. The linking cache already keys per package root (`Session::linking`, bounded at `LINKING_ROOTS_CAP`), and `import_graph` already filters the held members to the requesting document's parent directory, so the per-root material is present while the package queries are not: the resolve and check bundles are one per root but built over the full expansion. The editor side (`editors/vscode`) opens whatever folders the workspace holds and never tells the server a root; no LSP message carries the package boundary.

## Options

(a) A `PackageId` per package root: the session mints an id per parent directory (the link cache's own key), registers each document's tree under its root's id, and asks the package queries per id. The duplicate-name and cross-root resolve verdicts then follow the run each file's own package takes, and the linking cache's per-root grain becomes the package grain it already pays for. Cost: the query layer must accept more than one package id per database (`Db` registration becomes a per-id file set), every feature answer carries the id its document belongs to, and the cache keys move from the revision alone to (revision, id) unless the id set rides one revision.

(b) One root owns the session: the first document's (or the first manifest's) directory is the session's package, documents from another root keep the single-file answers (no package links, no cross-root duplicates) and answer the rename/definition classes without a package resolution. Cost: which root wins is a session-level policy the editor cannot correct without reopening the session, and the two-root case silently keeps one root's linked surfaces while the other reads package-free.

Neither direction is a migration detail: (a) re-keys the query database's registration surface, (b) re-keys what a session promises a multi-folder workspace. The author settles the grain.
