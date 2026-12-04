---
id: show-spelling-landing
description: "Land the ruled show/str spellings: float literal-preserving with the exponent band, string show quoted/escaped, str and interpolation raw, lowercase nan/inf"
status: open
priority: 2
type: task
tags: [M2, derive, display]
created_at: 2026-12-04T17:44:32.729082664Z
updated_at: 2026-12-04T17:44:32.729082664Z
---

Lands the author's 2026-12-05 ruling (card showaudit-show-spelling). The float rendering re-keys in crates/ds-vm/src/native/scalar.rs: the fraction dot always present (2.0 answers `2.0`), the shortest round-tripping decimal, exponent form past the Python band (decimal exponent >= 16 or <= -5), lowercase `nan`/`inf` — the `float_spellings_are_the_shortest_round_trip_decimal` pin re-keyed. The derive templates' string part renders quoted and escaped while `str(s)` and interpolation stay raw. std/json.ds's `has_dot_or_exp` patch retires. Pins: `str(x)` round-trips through `parse_float`, a derived record's string part renders the quoted form beside the float's dotted form, the nan/inf casing.
