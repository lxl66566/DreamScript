---
id: toolaudit-lsp-multiroot-linking-thrash
description: The linking cache is one (revision, root) slot; a session alternating two roots rebuilds the link pass and the bidirectional check per alternation
status: done
priority: 3
type: task
tags: [lsp, perf]
assignee: lane-toolres
created_at: 2026-12-04T04:24:33.376721037Z
updated_at: 2026-12-04T04:32:49.605199664Z
done_at: 2026-12-04T04:32:49.605199664Z
---
Found by the toolaudit fresh-eyes lane (ds-lsp review).\n\nEvidence: crates/ds-lsp/src/session.rs `Session::linking` keeps `linking_key: Option<(Revision, Option<PathBuf>, Arc<Linking>)>` - a single slot keyed by the revision and the requesting document's package root. A session holding documents under two roots (a multi-folder workspace, or a session serving files from unrelated directories) alternates the key's root on every request from the other folder, and each miss rebuilds the whole Linking: the import graph, resolve_package_linked, and analyze_resolved over every held member. The ambient and every other root's documents ride along in each rebuild (import_graph admits the ambient plus the members under the root, but the link pass and the check run over the expansion's whole tree set).\n\nProposed slice: key the cache per root (a small map root -> Linking, dropping the oldest root or a fixed two-slot LRU), or rule multi-root sessions out of scope in the crate docs and keep the single slot.