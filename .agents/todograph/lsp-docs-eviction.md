---
id: lsp-docs-eviction
description: Backend.docs never evicts on did_close; each opened URI holds an Arc<DocState> forever, so a long session grows unboundedly
status: done
priority: 2
type: task
tags: [M7, lsp]
assignee: unassigned
created_at: 2026-12-03T20:22:53.829339132Z
updated_at: 2026-12-03T20:22:53.829339132Z
---
Verified 2026-12-04 (lane tooling-review): crates/ds-lsp/src/server.rs:73-91 keep every didOpen entry ('a close keeps its entry; a reopen reuses it'). Evict on did_close when both locks are free; a reopen re-inserts trivially. The diagnostics publish path must keep working over the eviction.

## Landed (2026-12-04, lane lspfix)

`Backend::evict` runs after did_close's `publish_now`: both `try_lock`s must succeed (no in-flight publish or change section still reads the entry) and then the entry leaves the map. The close's own publish has already bumped the gate generation past every scheduled timer's captured one, so the entry serves no later message; a pending timer holding an Arc clone never resurrects anything (the generation check at its gate retires it, and it never touches the map). Reopen re-inserts through `state`. Pins in `crates/ds-lsp/src/server.rs` tests: close evicts despite a pending timer and the publish path works over the eviction (reopen publishes through a fresh gate); a held change lock keeps the entry. Red-checked by removing the `evict` call: the eviction pin fails, the skip pin holds.
