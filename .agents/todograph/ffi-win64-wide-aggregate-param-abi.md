---
id: ffi-win64-wide-aggregate-param-abi
description: "Win64 x64: a bound extern's two-GP-word aggregate parameter stages two register words where the ABI passes a 16-byte aggregate by reference"
status: open
priority: 2
type: task
tags: [ffi, abi, windows]
created_at: 2026-12-06T10:20:00Z
updated_at: 2026-12-06T10:20:00Z
---
The plan-side classification `crates/ds-lower/src/func/calls/marshal.rs` (`gp_aggregate_words`) admits a nominal struct of one or two GP fields on every host with no platform gate — no `cfg` exists on the classification or on either dispatch tier. Parameters stage each field as its own GP word: the enumerated transmute arms spell `fn(i64, i64, ...)` (`crates/ds-ffi/src/word.rs`) and the CIF path pushes two `Type::i64()` cells (`crates/ds-ffi/src/marshal.rs`'s `call_wide`). The x86_64 Windows ABI passes an aggregate of size over 8 bytes by reference — the caller makes the copy and hands one pointer — so a C twin `f(struct {int64_t a; int64_t b;})` reads its fields through that pointer while a DS `pt { x: int, y: int }` argument hands it two integers: the callee dereferences `x` as a pointer, reading garbage or faulting. Returns stay consistent (both sides take the hidden return pointer) and the one-GP-word aggregate (size 8) crosses in a register, so the break is exactly the 16-byte parameter — bare two-field structs, `handle`-field aggregates, and the wide family all included.

Windows-msvc sits in the supported matrix (`crates/ds-ffi/src/exports.rs`'s header names it), and the aggregate face landed 2026-12-04 — after the 2026-12-01 local Windows nextest run recorded in windows-e2e-residual — so the wide pins in `crates/ds-cli/tests/bind.rs` (`ds_use_pt`, the wide and shifted families) have never executed on Windows.

Probe evidence (the classification is correct where it was testable): a real gcc-compiled C twin through the `ds` binary on Linux x86-64 answered the SysV shapes exactly — `ds_use_pt(pt{x:3,y:5}, 100) = 3110` on the enumerated tier and `ds_use_wide(wide{h:42,extra:1}, 2, 3, 4) = 151` on the CIF tier — confirming the staging is per-field GP words, which is the very shape the Win64 parameter rule contradicts.

Slice: the small certain fix refuses two-word aggregate parameters on x86_64-pc-windows at the same lowering seam (`gp_aggregate_words` returning `None` under the target gate, the refusal naming the by-reference tier), leaving the one-word aggregate and the wide return (hidden-pointer consistent both sides) admitted; the real round stages the caller copy behind a pointer word for that target. Either landing needs a Windows run of the bind.rs aggregate pins to gate it.
