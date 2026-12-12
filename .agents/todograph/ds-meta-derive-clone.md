---
id: ds-meta-derive-clone
description: ds-meta deep-clones whole trees per deriving file even when no derive fires (derive.rs:129-149); a compile-throughput face outside the startup family
status: done
priority: 3
type: task
tags: [perf, comptime]
assignee: lane-metaclone
created_at: 2026-12-09T20:09:57.669584772Z
updated_at: 2026-12-09T20:16:30.36351342Z
done_at: 2026-12-09T20:16:30.36351342Z
---
## Design note 2026-12-10 (lane-treesurvey; code reading, no Ir measurement)

`ds_meta::expand` (exported as `expand_derives`, crates/ds-meta/src/lib.rs:17; body at crates/ds-meta/src/derive.rs:81) deep-clones every input file structurally before expanding — including files carrying no derive attribute (`if !has_expansion(ast) { out.push(Arc::new(ast.clone())); continue; }`, derive.rs:139-141) — a full copy of the tree's owned shape (~19,800 String fields, ~2,956 Boxes per the ambient census in startup-ambient-decode-lazy). The owned twin already avoids it: `expand_owned` (derive.rs:104) moves sole-owner trees through `Arc::make_mut` (no copy), clones a shared tree only when expansion work exists, and passes preexpanded-marked trees untouched; the production run path and the query layer use it (`crates/ds-cli/src/source.rs:1307`, `crates/ds-query/src/queries.rs:156`), so the startup family pays none of this. The paying faces are the borrowed-API callers: the artifact-generation faces (`crates/ds-stdlib/src/std_dsi.rs:114`, `crates/ds-stdlib/src/ambient_dsi.rs:90`, the gen-std-blob/gen-ambient examples) and the drift-gate suites (`crates/ds-stdlib/src/std_blob.rs:148,240`, `crates/ds-stdlib/src/ambient_blob.rs:187,245`) re-clone per generation and per gate run; `ds_meta::analyze` (crates/ds-meta/src/lib.rs:28-40) likewise deep-clones every `Borrow<Ast>` input into a fresh `Arc<Ast>` even when the caller already holds `Arc<Ast>` (`T = Arc<Ast>` matches `Borrow<Ast>`; its own doc points value-holders at `analyze_owned`). This is outside the startup family: it is artifact-generation, gate-suite, and embedder-API cost, unmeasured in Ir.

## Suggested slice

Clone-on-first-fire / probe-before-clone: `expand` takes `Arc<Ast>` handles (or an owned/borrowed enum) instead of `T: Borrow<Ast>`, probes `has_expansion` per file (the probe already exists, derive.rs:189), and hands a no-expansion file back as the same handle untouched — the deep clone then fires only when a derive actually fires, and only through `Arc::make_mut`'s shared-handle copy, which `expand_owned` already implements; borrowed callers holding `Arc<Ast>` route to `analyze_owned`. Gate: a callgrind probe over the paying faces — one derive-heavy file and one no-derive file through `expand`/`analyze` before and after — with the drift-gate suites green and artifacts byte-unchanged (the clone is the input copy; the expansion's output trees are identical either way).

## Landing 2026-12-10 (lane-metaclone; 93efa139 on lane/dsmetaclone)

The always-clone is gone from every paying face by rerouting them to `expand_owned` — the probe-before-clone shape already lived there, so ds-meta stays untouched and the borrowed `expand` keeps its test callers (its per-tree copy is intrinsic: `&Ast` in, owned `Arc<Ast>` out, nothing to probe away). Caller survey: no caller hands `expand` or `analyze` an `Arc<Ast>` today, so the analyze face's latent Arc clone has no paying caller and stays as-is. Changed faces: `std_dsi::generate` and `ambient_dsi::generate` plus the gen-std-blob/gen-ambient examples (sole-owned parses expand in place through `Arc::make_mut`, zero copies even where a derive fires), the blob drift gates' fresh expansions (same), and the two re-expansion gates (`the_served_bundle_trees_are_expansion_final`, `the_served_tree_is_expansion_final`) whose expansion-final handles now pass the probe untouched — the gates stay sound because `has_expansion` is the same predicate the expansion consumes; a tree still carrying work would run the real expansion and trip the byte/diag asserts. Evidence: `cargo nextest run -p ds-meta -p ds-stdlib -j 4` 67/67 green (both artifact-matches-fresh-generation gates and both blob drift gates are byte-pinned), re-running the gen examples wrote `std.ast`/`ambient.ast` byte-identical (git reports no artifact change), `cargo clippy -p ds-stdlib --all-targets -- -D warnings` clean, `cargo fmt --check` clean.
