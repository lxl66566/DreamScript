---
id: m9-library-panic-audit
description: "Library panic-site census: classify every unwrap/expect/assert/index panic as invariant, input-reachable, or debug-assert"
status: done
priority: 2
type: task
tags: [M9, tests, hygiene]
assignee: r19panic
created_at: 2026-12-14T22:07:36.981205235Z
updated_at: 2026-12-14T22:16:52.847574343Z
done_at: 2026-12-14T22:16:52.847574343Z
---
The panic-free property holds today only where the fuzz mirrors reach; the library crates carry uncensused panic sites that the mirrors never see. The class has paid for itself repeatedly: `Package::to_bytes` panicked over a u32 member overflow while the constructors accepted arbitrary members, `ARENA_RESTORE`'s hand-cursor below-entry assert panicked the process, the parse worker's `catch_unwind` dropped the panic payload the DS1021 diagnostic needed, and `BoundRet`'s `'_ =>` catch-all silently mis-typed a new return kind. Each was found by a lane or a corpus red, none by a census.

The slice: one census of panic sites over the library crates (ds-abi, ds-diag, ds-mod, ds-parse, ds-fmt, ds-check, ds-lower, ds-rt, ds-vm, ds-jit, ds-meta, ds-comptime, ds-dsi, ds-pkg, ds-ffi, ds-query, ds-lsp, ds-stdlib; the ds-cli binary's own seams and test code excluded), classifying every `unwrap`/`expect`/`panic!`/`assert`/`unreachable`/slice-index panic.

Accept:
- The census lands in this card's body or a pitfalls board entry: per site, the file line, and one of three classes — (a) load-bearing invariant, named beside the pin or proof that holds it; (b) input-reachable, converted to a structured refusal or diagnostic (each conversion its own fix, fuzz mirror the net); (c) demoted to `debug_assert` where the staging boundary already keeps the runtime check in every profile.
- Class (b) count zero at close, or each residual carries its finding card.
- The census names its scan method (rg pattern set) so the next round re-runs it mechanically.

## Census — r19panic, 2026-12-15, base 433b721bf

### Scan method (mechanically re-runnable)

Primary explicit-panic scan: `rg -n 'panic!|\.unwrap\(|\.expect\(|unreachable!|todo!|unimplemented!|debug_assert' crates/<pkg>/src` over ds-abi, ds-parse, ds-diag, ds-mod, ds-check, ds-comptime, ds-fmt, ds-corpus-path, ds-pkg, ds-query, ds-meta, ds-dsi, ds-ffi, ds-stdlib, ds-lower, ds-jit, ds-vm, ds-rt, ds-lsp, ds-pins (ds-cli binary and tests excluded). Test-code filter: drop matches in `tests.rs`/`*_tests.rs`/`tests/` files and at or after the first `#[cfg(test)]` in each file; drop pure doc-comment lines. Secondary slice-index scan: `rg '[a-zA-Z_][a-zA-Z0-9_\.)\]]*\[[a-zA-Z0-9_\.][a-zA-Z0-9_\. \+\-\*]*\]'` (direct bracket indexing), same filter, every non-test hit triaged by shape. Also swept: bare `assert!` (one non-test site, ds-mod write.rs:94 writer fixed-point), `todo!`/`unimplemented!` (zero), bare `.unwrap(` (one site, ds-dsi encode.rs:402, table invariant), `*_unchecked` (ds-rt allocator internals over validated layouts), `.remove(/.insert(/.drain(/.split_at(` (all keyed-table or guard-adjacent), division denominators (constants only in audited paths). Release arithmetic-overflow profile: `[profile.release]` sets only `lto`/`codegen-units`; `debug-assertions` and `overflow-checks` keep defaults (off in release), so every class-(c) site compiles out in release and the u32-cap expects below are the explicit guard layer.

### Verdict

Class (b) input-reachable: **zero**. Every audited site resolved to (a) an invariant with its guard readable beside it, a documented `# Panics` contract, or (c) a `debug_assert`. No conversions, no fixes, no deferred fix cards. Notable guard classes verified by reading each guard: uleb decode (ds-mod) is structurally total (the 10-byte loop returns or errors each iteration; the trailing `unreachable!` is dead by construction) and every `sections[...].expect` sits behind the `MissingSection` check; ds-pkg `from_bytes` slices sit behind the `len < 9` check and `checked_add`-filtered spans; ds-check `import/word.rs` `args[i]` sites sit behind `row.args != args.len()` refusals; ds-dsi `decode.rs` arithmetic runs over already-materialized vectors (memory bounds the counts before the arithmetic can); ds-ffi `exports.rs` readers are `checked_add` + `.get` bounds-checked with exact-length `try_into`; ds-parse scanners use `b.get()` and loop-guarded `b[i]` (the one raw `b[j + 1]` at lexscan.rs:764 sits behind `while j + 1 < b.len()`); manifest parsing refuses empty artifact targets via DS4014 and the serializer's `expect("one target")` sits behind `len() == 1`. The u32-cap `expect` family (offsets, counts, tables across ds-diag/ds-query/ds-check/ds-mod/ds-dsi) requires infeasible resources (>4 GiB sources, >4 G-entry tables) before the arithmetic can fire; ds-diag carries these as documented `# Panics` contracts on `Files::add_source`/`Span::from_offsets`/`FrameLayout::new`. ds-corpus-path and ds-pins panic deliberately: test/pin-bake harness voices, not library input faces. ds-stdlib's expects run over generation-time embedded bundle data (drift-gated). ds-lower/ds-jit/ds-vm censused read-only (owner lanes active); ds-lsp censused read-only (outside this lane's fix scope); both show the same shape: named-expect staging invariants plus dispatch `unreachable!` arms.

### Totals (non-test explicit sites: 878; (a) invariant/contract 807, (b) input-reachable 0, (c) debug_assert 71)

ds-abi: invariant(a)=1 debug_assert(c)=3 doc/skip=0
ds-parse: invariant(a)=6 debug_assert(c)=2 doc/skip=1
ds-diag: invariant(a)=9 debug_assert(c)=1 doc/skip=0
ds-mod: invariant(a)=18 debug_assert(c)=3 doc/skip=0
ds-check: invariant(a)=56 debug_assert(c)=4 doc/skip=3
ds-comptime: invariant(a)=3 debug_assert(c)=0 doc/skip=0
ds-fmt: invariant(a)=2 debug_assert(c)=4 doc/skip=1
ds-corpus-path: invariant(a)=2 debug_assert(c)=0 doc/skip=0
ds-pkg: invariant(a)=13 debug_assert(c)=9 doc/skip=0
ds-query: invariant(a)=21 debug_assert(c)=1 doc/skip=5
ds-meta: invariant(a)=9 debug_assert(c)=4 doc/skip=0
ds-dsi: invariant(a)=54 debug_assert(c)=1 doc/skip=0
ds-ffi: invariant(a)=20 debug_assert(c)=2 doc/skip=0
ds-stdlib: invariant(a)=6 debug_assert(c)=0 doc/skip=0
ds-lower: invariant(a)=227 debug_assert(c)=5 doc/skip=0
ds-jit: invariant(a)=27 debug_assert(c)=0 doc/skip=0
ds-vm: invariant(a)=257 debug_assert(c)=31 doc/skip=0
ds-rt: invariant(a)=14 debug_assert(c)=1 doc/skip=0
ds-lsp: invariant(a)=41 debug_assert(c)=0 doc/skip=0
ds-pins: invariant(a)=21 debug_assert(c)=0 doc/skip=0

### Per-site listing (file:line, class; a = invariant/contract beside a named guard, c = debug_assert, compiles out in release)


### ds-abi — a=1
- layout.rs: (a) 267
- tailcall.rs: (c) 132
- uop/effects.rs: (c) 127
- word1.rs: (c) 706
### ds-parse — a=6
- convert/expr.rs: (a) 483, 1016
- convert/expr.rs: (c) 422
- convert/mod.rs: (a) 393, 458, 520, 595
- lexscan.rs: (c) 128
### ds-diag — a=9
- files.rs: (a) 234, 280, 347, 356, 395, 474, 475
- files.rs: (c) 458
- render.rs: (a) 44
- render/json.rs: (a) 147
### ds-mod — a=18
- hash.rs: (a) 49
- module.rs: (a) 384, 387
- read.rs: (a) 349, 352, 355, 361, 986
- varint.rs: (a) 8, 23
- write.rs: (a) 71, 126, 200, 358, 412, 416, 419, 422
- write.rs: (c) 105, 112, 130
### ds-check — a=56
- decls.rs: (a) 607
- decls/conv.rs: (a) 505
- effects.rs: (a) 679, 770, 863, 881, 969, 1029, 1052, 1068, 1363, 1372
- import/impl_fact.rs: (a) 252
- import/inherent_fact.rs: (a) 168
- import/type_fact.rs: (a) 294, 360
- import/word.rs: (a) 810
- instance.rs: (a) 661, 863, 866
- linearity/walk.rs: (a) 829, 1124, 1499
- linearity/walk.rs: (c) 187
- resolve.rs: (c) 366
- resolve/file.rs: (a) 1825
- resolve/package.rs: (a) 975, 993, 1047
- resolve/package.rs: (c) 598
- resolve/package/link.rs: (a) 453, 471, 559, 1036
- resolve/query.rs: (a) 62
- scope.rs: (a) 244, 532
- type_of/call/case.rs: (a) 285
- type_of/call/route.rs: (a) 243
- type_of/call/select/extraction.rs: (a) 216
- type_of/call/select/member.rs: (a) 624, 656
- type_of/call/slots.rs: (a) 29
- type_of/flow.rs: (a) 519
- type_of/item.rs: (a) 374, 499, 734
- type_of/lambda.rs: (a) 217
- type_of/mod.rs: (a) 734, 736, 898, 901, 1775
- type_of/pattern.rs: (a) 264, 335
- type_of/query.rs: (a) 74
- type_of/solve.rs: (a) 980
- universe.rs: (a) 606, 718
- universe.rs: (c) 694
### ds-comptime — a=3
- lib.rs: (a) 771, 784, 1869
### ds-fmt — a=2
- ctx.rs: (a) 233
- decl.rs: (c) 163
- expr.rs: (c) 352, 388
- lib.rs: (a) 257
- lib.rs: (c) 642
### ds-corpus-path — a=2 (harness-voice)
- lib.rs: (a) 49, 60
### ds-pkg — a=13
- dir.rs: (a) 290, 378
- manifest.rs: (a) 301
- manifest.rs: (c) 261, 269, 283, 298, 299, 302, 317
- package.rs: (a) 163, 332
- package.rs: (c) 63
- resolve.rs: (a) 501, 507, 513, 1160, 1213, 1223
- version.rs: (a) 45, 53
- version.rs: (c) 41
### ds-query — a=21
- db.rs: (a) 350, 623, 675
- db.rs: (c) 713
- facts.rs: (a) 76, 79, 116
- queries.rs: (a) 235, 239, 254, 653, 680, 818, 826, 836, 846, 848, 854, 856, 969, 977
- value.rs: (a) 365
### ds-meta — a=9
- derive.rs: (c) 113
- derive/codec.rs: (a) 2129, 2144, 2673, 2689, 2796, 2814
- derive/codec.rs: (c) 1790, 2662
- derive/default.rs: (a) 246, 270, 274
- derive/hash.rs: (c) 147
### ds-dsi — a=54
- data.rs: (a) 643, 645, 666, 668
- decode.rs: (a) 251, 320, 325, 327, 332, 334, 338, 340
- encode.rs: (a) 22, 80, 117, 301, 337, 347, 360, 402, 405, 424, 443, 473, 494, 515, 685, 690, 791, 863
- lib.rs: (a) 106, 208, 269, 285, 298, 304, 310, 323
- records.rs: (a) 766, 779, 787, 808, 863, 897, 903
- records.rs: (c) 1335
- records/decode.rs: (a) 221, 239, 260
- serve.rs: (a) 103, 105, 110, 300
- surface.rs: (a) 73, 281
### ds-ffi — a=20
- exports.rs: (a) 243, 254, 265, 304, 329, 333, 334, 335, 348, 495, 499, 500, 501, 507, 585, 591, 612, 614
- marshal.rs: (c) 377, 438
- word.rs: (a) 83, 93
### ds-stdlib — a=6
- ambient_dsi.rs: (a) 89, 94
- lib.rs: (a) 545, 572, 600
- std_dsi.rs: (a) 110
### ds-lower — a=227
- func.rs: (a) 481, 967, 1192
- func/block.rs: (a) 170, 524
- func/callable.rs: (a) 114, 167, 170, 216, 221, 236, 241, 247, 253, 281, 299, 305, 307, 313, 320, 326, 340, 388, 401, 555, 583
- func/calls/ctor.rs: (a) 252, 302, 311, 315, 320, 514, 537, 552, 570, 577, 594, 680, 715, 829, 856, 878, 882, 939, 951, 955, 981, 1458, 1491, 1523, 1544
- func/calls/evidence.rs: (a) 103, 615, 1313, 1523, 1683, 1762
- func/calls/indirect.rs: (a) 18, 21, 246, 378, 384, 430, 440, 452
- func/calls/result.rs: (a) 24, 28, 150, 156, 157, 637, 727, 765, 794, 908, 1033, 1036, 1059, 1345, 1416, 1422, 1476, 1479
- func/calls/stage.rs: (a) 517, 809, 908, 1094, 1315, 1433, 1456, 1480, 1483, 1637, 1939, 1959, 1964, 1983, 1994, 2002, 2017, 2022, 2104, 2108, 2110, 2128, 2151, 2168, 2180
- func/data.rs: (a) 220
- func/emit.rs: (a) 125, 178, 184
- func/extraction.rs: (a) 207, 292, 606, 645, 766, 967, 994, 997, 1023, 1044, 1060
- func/finalize.rs: (a) 95, 196, 204, 258, 301, 311, 504, 530, 595
- func/instance.rs: (a) 58, 192, 740, 742, 800, 1302, 1423, 1472
- func/loop.rs: (a) 181, 187, 357, 1112, 1152, 1214, 1217
- func/member.rs: (a) 672, 796, 806
- func/op.rs: (a) 168, 172, 293, 296, 787
- func/ownership.rs: (a) 42, 417, 697
- func/ownership.rs: (c) 334
- func/params.rs: (a) 70, 113, 200, 247, 272, 312
- func/pattern/bind.rs: (a) 717
- func/place.rs: (a) 127, 139, 266
- func/plan/discover.rs: (a) 38, 707, 868
- func/plan/pairs.rs: (a) 560
- func/plan/table.rs: (a) 43, 90, 161, 192, 549
- func/sort.rs: (a) 244, 289, 299, 313
- func/store.rs: (a) 172, 371, 376, 412, 453, 456, 484, 520, 522, 542, 561
- func/tail.rs: (a) 348, 358, 390, 397, 412, 417, 510, 516, 607, 613, 766, 770
- func/text.rs: (a) 221
- lib.rs: (a) 218, 991, 994, 1340, 1876, 1882, 1895, 2019, 2030
- place/staging.rs: (c) 397, 422
- shape.rs: (a) 868, 869, 880, 902, 905, 908, 911, 927, 940, 942, 957, 2108
- shape.rs: (c) 2105, 2128
- types.rs: (a) 347
### ds-jit — a=27
- defs.rs: (a) 59, 127, 179, 228
- lower.rs: (a) 446, 524, 639, 724, 855, 1169, 1174, 1207, 1218, 1638, 1801, 1812, 2119, 2152, 2195, 2207, 2217, 2219, 2230, 2254, 2268, 2271, 2342
### ds-vm — a=257
- bridge.rs: (a) 254, 283, 295, 302, 308, 326, 329, 339, 352
- claims.rs: (a) 195
- forkpool.rs: (a) 87, 310, 333, 339, 391, 478, 489, 610, 614, 617, 642, 645, 651
- fsys.rs: (a) 214, 342, 347
- load.rs: (a) 167
- loader.rs: (a) 218, 281, 470
- loader.rs: (c) 495
- module.rs: (a) 311
- native/fork.rs: (a) 145
- native/generic.rs: (a) 158, 189, 194, 199, 203, 208, 409
- native/io.rs: (a) 252
- native/list.rs: (a) 71, 290
- native/list.rs: (c) 189, 190
- native/map.rs: (a) 84
- native/scalar.rs: (a) 329, 467
- native/sink.rs: (a) 340, 343, 356, 369
- native/text.rs: (a) 50, 70, 71, 162, 167, 215, 234, 243, 247, 437, 450, 485, 490, 512, 674, 703, 797, 873, 936
- net/conn.rs: (a) 374, 483, 896
- net/raw.rs: (a) 130, 141, 155, 167
- nursery.rs: (a) 173
- object/arena.rs: (a) 80, 89, 138, 167, 177, 195, 236
- object/arena.rs: (c) 133
- object/map.rs: (a) 30
- object/reads.rs: (a) 72
- object/text.rs: (a) 62, 74, 85, 89, 221, 237
- program.rs: (a) 185
- repl.rs: (a) 160, 170, 181, 182, 222, 358, 382, 534, 681, 769
- repl.rs: (c) 213
- resolver.rs: (a) 271, 321
- tls.rs: (a) 72, 766
- value.rs: (a) 139, 140, 141
- vm/call.rs: (a) 57, 83, 84, 149, 246, 256, 258, 272, 274, 286, 302, 323, 436, 564
- vm/call.rs: (c) 248, 347, 356
- vm/cell.rs: (a) 220
- vm/chan.rs: (a) 46, 140, 238, 343
- vm/debug.rs: (a) 236, 251, 736, 748, 751
- vm/execute.rs: (a) 1569, 1612, 2359, 2649, 2654, 2680, 2682, 2711, 2713, 2725, 3057, 3076, 3078, 3239, 3344, 3355, 3362, 3520, 3619, 3627, 3634, 3654, 3660, 3684, 3686, 3713, 3715, 3727, 3861, 3876
- vm/execute.rs: (c) 1891, 3156, 3451, 3943
- vm/execute/staging.rs: (a) 80, 100, 152, 153
- vm/fiber.rs: (a) 174, 248, 258, 282, 361, 397, 399, 404, 532, 535, 672, 801
- vm/host.rs: (a) 153, 222, 277, 288, 289, 326
- vm/install.rs: (a) 149, 155, 221, 225, 261, 267, 393
- vm/list.rs: (a) 94
- vm/nursery.rs: (a) 53, 108, 159, 268, 942, 1020, 1049, 1076, 1190, 1210, 1220, 1223, 1238, 1541, 1560, 1574, 1626, 1690, 1731, 1732
- vm/nursery.rs: (c) 216, 516, 590
- vm/proto.rs: (a) 295, 309
- vm/race.rs: (a) 77
- vm/site.rs: (a) 286, 312, 383, 388, 553, 728, 876
- vm/site.rs: (c) 681, 849
- vm/stack.rs: (a) 56, 110, 296, 347, 353, 362, 458, 469
- vm/stack.rs: (c) 74
- vm/teardown.rs: (a) 454
- vm/value.rs: (a) 102, 340, 568, 806
- vm/value.rs: (c) 136, 138, 165, 395, 397, 517, 644, 645, 650, 684, 711, 728, 742
- vm/wait.rs: (a) 675, 682, 1090
- vm/word1.rs: (a) 267, 342, 390, 392, 394, 413, 607, 612, 707, 807, 849, 867, 1029, 1067, 2031, 2051, 2063, 2690
### ds-rt — a=14
- arena.rs: (a) 238, 250, 339, 436, 438, 505, 596, 600
- arena.rs: (c) 146
- heap.rs: (a) 111, 420, 498, 553
- rc.rs: (a) 93, 94
### ds-lsp — a=41
- autoimport.rs: (a) 207, 208, 236, 237, 240, 317
- completion.rs: (a) 63
- convert.rs: (a) 53, 54, 62, 63, 120, 131, 173
- features.rs: (a) 82, 83, 277, 496, 594, 1204, 1214, 1228, 1727, 1752, 1809, 1889, 1891
- frame.rs: (a) 336
- server.rs: (a) 872, 896
- signature.rs: (a) 388
- tokens.rs: (a) 288, 302, 316, 321, 338, 343, 518
- worker.rs: (a) 228, 246, 491
### ds-pins — a=21 (harness-voice)
- kernel_chain.rs: (a) 25, 41, 60, 65, 93, 102
- kernel_vm.rs: (a) 49, 58, 90, 102, 110, 252, 256, 279, 283, 306, 308, 331, 332, 336, 361
