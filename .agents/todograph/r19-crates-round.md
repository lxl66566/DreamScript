---
id: r19-crates-round
description: "Fresh audit round r19: comptime, query, pkg, and the small support crates"
status: done
priority: 2
type: task
tags: [audit]
assignee: r19crates
created_at: 2026-12-14T21:56:15.51686521Z
updated_at: 2026-12-15T00:00:00Z
---

Audit of ds-comptime, ds-query, ds-pkg, and the small support crates (ds-dsi, ds-ffi, ds-meta, ds-diag, ds-corpus-path) on lane/r19-crates.

Findings and dispositions:

1. P1, fixed (commit 3b8995c01): a NaN comptime answer crossed the embed as the canonical quiet NaN while the runtime's own arithmetic answers the platform's NaN bits; under bit-structural equality the folded call compared differently from the same computation at run (a comptime fn answering 0.0/0.0 compared unequal to a runtime 0.0/0.0). The three float embed arms now refuse the answer with its own diagnostic; finite answers keep their bits (the shortest round-trip spelling carries the sign word, -0.0 covered by test). Residual seam, deliberately not pursued (ds-lower/ds-abi ground): a bit-exact float pool constant could lift the refusal someday; the honest refusal is the correct M6 state.

2. P2, fixed (same commit): Budgets::spend subtracted the drive's unconsumed steps from its charge unchecked; a run refused at the entry door before any step decoded leaves a stale count past its own charge (debug-build overflow panic). Now saturating.

3. No finding, checked and clean: ds-comptime fence admission (pure/trap-only rows, member doors, deinit gate, hole gate), budgets (fuel, heap words, compile-wide pool), const dependency leveling and cycle refusal, reflection table (thread-local, u8-capped with its own refusal). ds-query: value-equality renewal engine, reverse-edge resync, cycle paths, randomized edit-sequence invariants all sound; the Deps linear-to-hash upgrade kills the earlier O(n^2) grain trap. ds-pkg: version parse and semver precedence correct (build metadata as a documented total-order tiebreak, Eq/Hash/Ord consistent); traversal faces guarded (bundle member paths refuse `..`, remote names refuse traversal spellings, store is content-addressed with atomic writes and rehash validation); path deps allowing `..` is intentional (canonical-dir comparison; `../lib` tests); no lockfile exists by design (manifest is the lock, deterministic lock_bytes serializer tested). Small crates: ds-dsi decode digest-and-bounds checked, ds-diag panics all documented u32-bound guards, ds-ffi export-table reads bounds-checked, ds-meta layering clean, ds-corpus-path test-only with documented panics.

Verification: ds-comptime 77/77, ds-pkg + ds-query + ds-diag + ds-corpus-path 262/262, clippy -D warnings clean over all eight audited crates.

Pre-existing workspace issue, not this lane's: `.agents/todograph/fmt-literal-separator-drop.md` carries merge-conflict markers (doctor flags missing_frontmatter), left by another lane.
