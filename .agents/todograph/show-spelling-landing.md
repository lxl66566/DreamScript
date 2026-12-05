---
id: show-spelling-landing
description: "Land the ruled show/str spellings: float literal-preserving with the exponent band, string show quoted/escaped, str and interpolation raw, lowercase nan/inf"
status: done
priority: 2
type: task
tags: [M2, derive, display]
assignee: lane-r1-show
created_at: 2026-12-04T17:44:32.729082664Z
updated_at: 2026-12-04T21:04:34.273560965Z
done_at: 2026-12-04T21:04:34.273560965Z
---

Lands the author's 2026-12-05 ruling (card showaudit-show-spelling). The float rendering re-keys in crates/ds-vm/src/native/scalar.rs: the fraction dot always present (2.0 answers `2.0`), the shortest round-tripping decimal, exponent form past the Python band (decimal exponent >= 16 or <= -5), lowercase `nan`/`inf` — the `float_spellings_are_the_shortest_round_trip_decimal` pin re-keyed. The derive templates' string part renders quoted and escaped while `str(s)` and interpolation stay raw. std/json.ds's `has_dot_or_exp` patch retires. Pins: `str(x)` round-trips through `parse_float`, a derived record's string part renders the quoted form beside the float's dotted form, the nan/inf casing.

## Landed (2026-12-05, lane-r1-show, machine landing of the author's 2026-12-05 ruling)

The float face re-keyed in `crates/ds-vm/src/native/scalar.rs`: a `FloatText` Display wrapper over Rust's Debug spelling (already the shortest round-tripping decimal with the dot always present and the exponent band at decimal exponent >= 16 / <= -5 — verified against a rustc probe) with NaN re-spelled lowercase; `str_fixed`'s NaN word follows (`nan` at any width). New `str_show` builtin row on the reserved slot 5 (ids.rs const, rows.rs row, VM body rendering `format!("{s:?}")` through the scalar stack buffer with the growing fallback); the ambient's `impl show for string` now routes through it and the derive templates drop `string` from PRINTABLE, so a derived record's string parts render the quoted, escaped face beside the float's dotted form while `str` and the interpolation stay raw. json.ds's writer-side `has_dot_or_exp` patch retired (the parser's token split keeps the fn). Pins: the re-keyed `float_spellings_are_the_shortest_round_trip_decimal` (band edges 1e15/1e16/1e-4/1e-5, `-0.0`, `nan`, the round-trip leg over `parse_float`) and `str_show_renders_the_quoted_escaped_form` (escapes, DEL as `\u{7f}`, a combining mark, printable unicode raw). Expected-output sweep re-keyed 11 sites (conformance tutorial/box/bytes/member_clause/native-binding goldens, box_face, package's derived-ambient golden, the toml fixture's `toml_float_text` collapsed to `str(v)` beside its golden, ds-lower's pure_builtin probe golden and the interpolation e2e whose harness prelude grew the ambient's own string face) and `docs/en/reference.md` regenerated; tutorial.md and status.md gained the ruled spelling sentences. The std artifacts reseated (ambient ast/dsi/dsmod, bundle blob/dsi/dsmod, std_identity — json.ds's edit re-keys the member identity; the dsmod generators ran last over the final fold). Tests green: ds-vm 776, ds-abi/ds-meta/ds-stdlib/ds-lower 1144, ds-cli 866, ds-jit 70, clippy `-D warnings` clean over the touched crates. Improvement card created: strfixed-doc-clamp (the stale 767 window docs).
