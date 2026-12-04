---
id: showaudit-show-spelling
description: "Show/str spelling policy: floats lose the fraction and never use an exponent, strings render raw; decide the literal vs report form"
status: done
priority: 2
type: decision
tags: [audit, display, decision, derive]
created_at: 2026-12-04T11:24:27.839101648Z
updated_at: 2026-12-04T17:43:20.86789649Z
done_at: 2026-12-04T17:43:20.86789649Z
---
Fresh audit of the display face (lane showaudit, 2026-12-04, measured with `ds run` over the lane's base). Facts:

- `str`/`show` of a float is Rust's `Display`: the shortest round-tripping decimal, never an exponent form, `-0.0` answers `-0`, `NaN` answers `NaN`, the infinities `inf`/`-inf`, and an integral value loses its fraction (`2.0` answers `2`, so the text reads back as an int literal). The extremes keep their whole expansion: `1e300` answers 301 digits, the smallest subnormal 326 bytes (`crates/ds-vm/src/native/scalar.rs`, pinned by `float_spellings_are_the_shortest_round_trip_decimal`).
- `str`/`show` of a string is the string itself: no quotes, no escapes, control characters raw. A derived show therefore splices raw text into its construction spelling (`pair { a: x"y\z` across a real newline), and interpolation is identical by construction (`"$s"` lowers to `str(s)`).
- Every consumer that needs a literal re-derives the spelling: the JSON writer appends `.0` when the text carries no dot or exponent (`std/json.ds`'s `has_dot_or_exp`), the toml writer spells `nan`/`inf` lowercase, and `str_fixed` is the only width-bound formatter.

Decision points: (a) does `str(float)` keep the report form (Rust Display: no exponent, `2` for `2.0`) or move to a literal-preserving spelling (`2.0`, an exponent form past some band)? (b) does a string's `show` stay raw, gain a quoted/escaped spelling, or split into a separate debug/repr face? (c) are `NaN`/`inf` the language capitalization (toml's reader accepts any case while `str` spells `NaN`)? The answers key the ds-meta derive templates' string and float parts, so they must land before any other spelling change.

Ruled (2026-12-05, the author in person): (a) float str/show goes literal-preserving — the fraction dot always present (2.0 answers `2.0`), the shortest round-tripping decimal, exponent form past the Python band (decimal exponent >= 16 or <= -5), so `str(x)` reads back as the same float; (b) the two faces split — `str(s)` and interpolation stay raw text (the concat/human face; interpolation already lowers to `str(s)`, so println behavior is unchanged), while `show` of a string and every derived show's string part render quoted and escaped (Rust Debug form), so a derived record renders readable structure instead of splicing raw text across newlines; (c) `nan`/`inf` lowercase, matching the toml writer. Landing (card show-spelling-landing) re-keys the float rendering, the derive templates' string and float parts, and retires json's has_dot_or_exp patch.
