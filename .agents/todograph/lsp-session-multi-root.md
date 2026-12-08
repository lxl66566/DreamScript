---
id: lsp-session-multi-root
description: "Decision: one session's package grain over two package roots (a PackageId per root, or one root owning the vocabulary)"
status: done
priority: 3
type: decision
assignee: lane-lsp-roots
created_at: 2026-12-04T07:50:53.593902453Z
updated_at: 2026-12-05T22:50:23.236346164Z
done_at: 2026-12-05T22:50:23.236346164Z
---
## Question

What package grain does one LSP session carry? The session is documented as one package namespace over every open document, but the mixed grain is the part no ruling names: `Session::import_graph` binds the link pass over the request document's own directory while the resolve and check queries read `PackageId::new(0)` — every open document. Two documents from different package roots therefore report each other's names as duplicates, and a dependency surface binds for one root's request while the analysis it feeds is built over both roots' trees.

## Facts

The document table, the ambient registration, and every feature answer ride one `Session`; `PackageId::new(0)` is the only package id the queries are asked for. The linking cache already keys per package root (`Session::linking`, bounded at `LINKING_ROOTS_CAP`), and `import_graph` already filters the held members to the requesting document's parent directory, so the per-root material is present while the package queries are not: the resolve and check bundles are one per root but built over the full expansion. The editor side (`editors/vscode`) opens whatever folders the workspace holds and never tells the server a root; no LSP message carries the package boundary.

## Options

(a) A `PackageId` per package root: the session mints an id per parent directory (the link cache's own key), registers each document's tree under its root's id, and asks the package queries per id. The duplicate-name and cross-root resolve verdicts then follow the run each file's own package takes, and the linking cache's per-root grain becomes the package grain it already pays for. Cost: the query layer must accept more than one package id per database (`Db` registration becomes a per-id file set), every feature answer carries the id its document belongs to, and the cache keys move from the revision alone to (revision, id) unless the id set rides one revision.

(b) One root owns the session: the first document's (or the first manifest's) directory is the session's package, documents from another root keep the single-file answers (no package links, no cross-root duplicates) and answer the rename/definition classes without a package resolution. Cost: which root wins is a session-level policy the editor cannot correct without reopening the session, and the two-root case silently keeps one root's linked surfaces while the other reads package-free.

Neither direction is a migration detail: (a) re-keys the query database's registration surface, (b) re-keys what a session promises a multi-folder workspace. The author settles the grain.

## Ruling

A PackageId per root (made by the manager, machine-made, 2026-12-06). The language's package grain is one ds.pkg root; a workspace naming two package roots is two packages, and one root owning the vocabulary would answer hover/go-to-def from the wrong package's member tables for the other root's files. One server session carries one package context per workspace root: each root resolves its own PackageId and its own compiled tables; a file belongs to the nearest enclosing package root; names never leak across roots (a root's diagnostics stay its own). A workspace folder that is not a package root (no ds.pkg, or a plain folder over one) follows whatever today's single-root behavior is, unchanged.

## Landed state

Landed 2026-12-06 on `lane/lsp-roots`. The query database holds one member set per package id: the default id 0 is every plain registration's home (the CLI/REPL grain, unchanged), `add_file_in`/`add_entry_file_in` register under a minted id, `add_member_in` seats an already-registered file in another package's set (the ambient joins every served package; a held document joins the enclosing roots it sits below, so the composition the link cache already walked stays the composition the id's tables hold), and the package-grain computes answer per id while the file-grain slices route through the file's home package (`Ctx::member_package`). The session mints one id per held document's parent directory — the linking cache's own key — and every package query the features read carries the document's own id (`Session::package_of`); the graphless path reads its root's query values instead of one all-documents package, and the linked pass builds over `Expanded` of the root's id, so the analysis it feeds is no longer built over both roots' trees. Roots hold their ids for the session's life (ids are never reused); a cache key stays one revision — the file-set input is one global input, so any registration invalidates every id's package values, the conservatism the revision-keyed linking cache already pays.

Pins: ds-query `two_minted_packages_answer_their_own_tables` (same name in two ids is no duplicate, a use never resolves into the other id's member, a join grows the joined set, a ghost id refuses); ds-lsp `two_roots_answer_their_own_tables_and_never_each_others` (each root's diagnostics stay its own, definition/hover in root A answers A's tables and never B's members and vice versa) beside the unchanged single-root grain (`duplicate_across_documents_reports_in_both`, the composition and alternation pins).

