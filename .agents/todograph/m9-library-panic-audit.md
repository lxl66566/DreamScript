---
id: m9-library-panic-audit
description: "Library panic-site census: classify every unwrap/expect/assert/index panic as invariant, input-reachable, or debug-assert"
status: open
priority: 2
type: task
tags: [M9, tests, hygiene]
created_at: 2026-12-14T22:07:36.981205235Z
updated_at: 2026-12-14T22:07:36.981205235Z
---
The panic-free property holds today only where the fuzz mirrors reach; the library crates carry uncensused panic sites that the mirrors never see. The class has paid for itself repeatedly: `Package::to_bytes` panicked over a u32 member overflow while the constructors accepted arbitrary members, `ARENA_RESTORE`'s hand-cursor below-entry assert panicked the process, the parse worker's `catch_unwind` dropped the panic payload the DS1021 diagnostic needed, and `BoundRet`'s `'_ =>` catch-all silently mis-typed a new return kind. Each was found by a lane or a corpus red, none by a census.

The slice: one census of panic sites over the library crates (ds-abi, ds-diag, ds-mod, ds-parse, ds-fmt, ds-check, ds-lower, ds-rt, ds-vm, ds-jit, ds-meta, ds-comptime, ds-dsi, ds-pkg, ds-ffi, ds-query, ds-lsp, ds-stdlib; the ds-cli binary's own seams and test code excluded), classifying every `unwrap`/`expect`/`panic!`/`assert`/`unreachable`/slice-index panic.

Accept:
- The census lands in this card's body or a pitfalls board entry: per site, the file line, and one of three classes — (a) load-bearing invariant, named beside the pin or proof that holds it; (b) input-reachable, converted to a structured refusal or diagnostic (each conversion its own fix, fuzz mirror the net); (c) demoted to `debug_assert` where the staging boundary already keeps the runtime check in every profile.
- Class (b) count zero at close, or each residual carries its finding card.
- The census names its scan method (rg pattern set) so the next round re-runs it mechanically.
