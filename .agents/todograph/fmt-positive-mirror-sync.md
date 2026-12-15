---
id: fmt-positive-mirror-sync
description: "the ds-fmt POSITIVE mirror has no parse-suite sync pressure: a new parser positive lands ungated by the formatter"
status: done
priority: 3
type: task
tags: [fmt, parse, coverage]
assignee: r19fmt
created_at: 2026-12-14T20:41:52.734846607Z
updated_at: 2026-12-14T20:54:21.031329657Z
done_at: 2026-12-14T20:54:21.031329657Z
---
Found on audit lane r19audit2 (2026-12-15, machine-made, against tip ea961be3f): the formatter's parser-positive mirror has no sync mechanism from the parse suite it mirrors. `crates/ds-fmt/tests/common/mod.rs` keeps `POSITIVE` as a hand-maintained copy of `crates/ds-parse/tests/parse_suite.rs`'s `parses!` positives ("kept as raw sources, like rustfmt keeps its own fixtures"), and its only sync pressure is a self-referential count pin — `positive_fixtures_round_trip` asserts `POSITIVE.len() == 118` ("keep in sync with ds-parse positives"). ds-parse carries no count pin of its own (no such literal in parse_suite.rs), so a landing that adds a parser positive grows parse_suite alone: the new form reaches no formatter gate (the corpus fixed-point walk covers conformance/ and ds-cli fixtures/ only, not parse_suite), and neither pin moves. The intended invariant — pitfalls front-end: "every feature-positive the parser accepts must round-trip through the formatter" — then holds only while someone remembers to copy the fixture.

Evidence: `rg -n "POSITIVE|118" crates/ds-parse/tests/parse_suite.rs` answers nothing; the macro form means no shared const exists to count.

Accept: a landing that adds a parse positive cannot skip the formatter. Cheapest shape: a count pin beside the `parses!` invocations in parse_suite.rs (one test counting the suite's own positives, the way the fmt side counts its mirror), so the parse-side landing reds until the fmt mirror grows; or the two suites share one fixture const and both gates read it. The fmt mirror stays raw-source (its comment's rustfmt-style rationale stands either way).

Landed on lane r19fmt (2026-12-15, machine-made): single fixture const, not count pins. Count pins cannot cross the crate boundary (the parse side cannot see the fmt mirror without inverting layering), and a parse-side self-pin reds on any positive change but does not force the mirror. The fixtures now live once in `crates/ds-parse/tests/common/positives.rs` as `name => src` entries inside one `positive_fixtures!` invocation: `parse_suite.rs` defines the macro as one named parse test per entry, and `crates/ds-fmt/tests/common/mod.rs` defines it as the raw-source slice its `POSITIVE` const includes, so a new parser positive reaches the formatter gates in the same landing by construction. The `118` pin in `corpus.rs` is gone (counts cannot diverge when both sides read one file). Mirror reconciled while landing: the parse suite had grown 20 positives the mirror lacked (separators, guard tails, interpolation-hole continuations, fn-type slot spellings, selection forms) — all pass the formatter gates as-is; the mirror also carried 17 formatter-side shapes (doc-run placements, trailing-lambda disambiguation, pattern-shape corpus) that had no `parses!` entry — they are now named entries of the same file and the parse suite runs them as parse tests too (138 entries total). Suite: ds-parse + ds-fmt 439 tests green; fmt --all and clippy -D warnings clean.
