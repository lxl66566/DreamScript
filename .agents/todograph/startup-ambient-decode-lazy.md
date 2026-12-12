---
id: startup-ambient-decode-lazy
description: One flat or lazy-section decode seam over the ambient artifact family (.dsi 15.8%, .ast 14.8%, dsmod splice 4.9% of a cold run's Ir)
status: done
priority: 2
type: task
tags: [perf, startup]
created_at: 2026-12-08T21:26:06.225403117Z
updated_at: 2026-12-09T20:17:35.967714274Z
done_at: 2026-12-09T20:17:35.967714274Z
---
## Design survey 2026-12-09 (lane-amblazy; callgrind on this host, exclusive flock)

The ambient `.ast` blob face (8.20M Ir of the 19.67M family, 8,201,186 measured in-run at HEAD 4ee5394b) splits, from a decode-only probe (parse + register + one decode, 9,168,093 Ir total): serde machinery ~4.5M (the `Span` Deserialize alone 1.64M for ~30k spans, `Ident` 0.33M for ~19.8k string fields, SeqAccess per Vec field even when empty — `Vec<Trivia>` 0.30M —, varint loops 0.24M exclusive plus inlined), allocation ~2.2M decode-side (19.8k `String` fields + ~3k Box + non-empty Vecs, one malloc each; glibc free rides the run's teardown), memcpy 0.72M (one small copy per String), UTF-8 validation 0.36M (one per String field). Tree populations: 383 items, 699 stmts, 3364 exprs, 1704 types, 280 patterns, 4741 idents, 19,800 string fields, 2956 Boxes, postcard wire 188,397 bytes (~44 Ir/byte). The `.dsi` face (8.76M) is postcard 4.55M + ServedTables rebuild 2.06M + consts IdTable 1.97M; the rebuild re-clones every String the decode just built (names table, def/method names, name-keyed map keys) because `convert_tables` takes `&PrefixDsi` and the artifact parks for per-serve row reads. The dsmod splice face (2.71M) is already the G3.5 flat format; its cost is validation and record clones, not a wire walk.

## Options

- (a) Flat fixed-width + string table, decode straight into the owned tree: kills serde machinery, varint loops, and per-field UTF-8; keeps the allocation floor and the small copies. Prototyped below.
- (b) Lazy sections: rejected on measurement — the cold run's served analyze consumes the whole ambient tree (declaration phase + body walk 14.75M + linearity 2.91M + consts build), so nothing escapes decode on the measured path; laziness only helps processes that compile fewer members than the artifact ships.
- (c) Zero-copy/dedup: impossible for `.ast` without changing `ds_parse`'s owned tree type (consumers read Strings/Vecs/Boxes cross-crate). Real for `.dsi` — decode straight into `ServedTables` with move-not-clone (est. 1.5–2M) — but that payload is the shared user-package script-cache format, so it is format-ruling territory, not a lane-side representation change.
- (d) Hand-written postcard-compatible reader (drop serde, keep varint bytes): no artifact regen, but keeps the varint loops and per-string validation; strictly dominated by (a) on Ir, and (a)'s regen flow already exists and is pin-enforced.

## Prototype (option a, both blob loaders)

`ds_stdlib::ast_wire`: fixed-width little-endian u32 fields over a DFS tag stream, deduplicated string table (one UTF-8 validation per payload), file id once per tree (encoder refuses multi-file trees), depth cap 2048, byte-budget-bounded counts (no allocation bombs), magic + version byte refusing the postcard payload by name. Both `ambient.ast` and `std.ast` load through it; the drift gates re-encode a fresh parse through the codec and compare; the gen examples regenerate. Artifacts: ambient.ast 188,413 → 242,920 bytes, std.ast 184,650 → 243,080 bytes (fixed-width trades bytes for walk cost; +110 KB embedded). Every contract kept: 16-byte source-hash header, decoded file-id check, pure-cache fallback on any miss, postcard stays as the tests' tree-equality oracle. New fuzz target `fuzz_ast_blob` pins decoder totality. Blast radius checked: only ds-stdlib reads the blobs; no fuzz generator or tool consumed the blob bytes (the dsmod seed generators touch the dsmod format, untouched). Suites: ds-stdlib 48/48, ds-cli + ds-dsi 982/982, clippy `-D warnings` clean.

## Measured numbers

Decode-only probe: 9,168,093 → 7,141,915 total; face ≈ 7.99M → 5.96M (−2.03M, −25%). Whole-run callgrind (before/after, same host, exclusive flock, `ds run --no-cache benchmarks/startup/trivial.ds`): 54,604,104 → 52,571,929 (−2,032,175, −3.72%); the blob face 8,201,186 → 6,177,429 (−2,023,757), so the whole-run delta is the face delta and nothing else moved. Warm path untouched by construction (cache hits never decode the blob); the floor's link cost gains only +110 KB of data pages.

## Gate

The lane gate asks ≥4M Ir (20% of the family). Measured 2.03M (10.3%): FAILED. The remainder is structural: ~2.2M decode-side allocation plus ~0.6M copies are the owned output tree's shape (19.8k one-malloc String fields), not the wire's cost, and ~2.0M is the near-floor walk. No wire format that decodes into the same `Ast` can cross the gate; only a representation ruling on the tree type (arena/Arc<str>-shaped fields) could lift the floor, which is cross-crate scope.

## Ruling proposal (2026-12-09, machine)

Recommendation: do not adopt the flat decode seam as a cold-start lever at the current bar, and treat this branch as the parked spike, revisitable under explicit triggers. The working codec is complete and contract-clean, so the residual cost of adopting later is only re-review, not rework. Triggers that reopen it: (1) the `.dsi` face moves — decode-straight-into-ServingTables with move-not-clone is the family's remaining real seam (est. 1.5–2M) and needs its own representation ruling because the payload is the shared script-cache format; (2) an embedder or distribution need makes the AST artifacts mmap-able position-independent sections worth their bytes (the codec is that format: versioned, magic-checked, position-independent, total on any input); (3) a ruling reshapes `ds-parse`'s tree toward arena/Arc<str> fields, lifting the allocation floor the wire cannot. Rejected on evidence, not convenience: lazy sections (the cold path reads everything), zero-copy into the recursive tree (type change across every consumer), postcard-compatible reader (dominated by the flat codec). The artifacts on this branch are the codec's bytes; reverting the branch restores the postcard artifacts, so the decision stays one merge away either way.
待裁决 (2026-12-09, lane-amblazy): the gate failed at 2.03M measured (bar 4M); the option table, probe and whole-run numbers, and the machine ruling proposal sit in the body above. The spike is committed on branch lane/ambient-lazy (ad6ae0b4, artifacts regenerated, all affected suites green) and reverts cleanly; adoption, rework, or rejection are one review away.
Ruled (2026-12-09, the manager, machine-made): the flat wire spike (lane/ambient-lazy, ad6ae0b4, parked unmerged) stays parked — it missed the contingent gate honestly (2.03M Ir = 10.3% of the family vs the 20% bar) and its own cost analysis shows the allocation floor belongs to the ds-parse owned tree (19.8k single-malloc String fields), so wire-format work under the same output type cannot clear any meaningful bar. The lever this card actually surfaces is the tree representation: open ds-parse-tree-representation for it. Revisit landing the codec only together with that ruling.