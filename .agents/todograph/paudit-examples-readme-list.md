---
id: paudit-examples-readme-list
description: examples/README.md's per-example list is unpinned; a renamed example leaves a stale row
status: open
priority: 3
type: task
tags: [M9, S, docs, gated]
created_at: 2026-12-04T07:43:28.522919069Z
updated_at: 2026-12-04T07:43:28.522919069Z
---
`examples/README.md` carries one bullet per example with its surface description, and the docs claim "all gated end to end by `crates/ds-cli/tests/examples.rs`". The gate (`every_example_has_a_gate`) only asserts that each `examples/*.ds` has a test in the suite: a removed example leaves its README bullet stale, and a new example needs no row, so the one reader-facing list of the examples drifts silently.

`conformance/README.md` has exactly this gate (`the_readme_file_list_names_every_corpus_file`, the table's first column against `conformance/*.ds` plus the `library/` staging). Mirror it over the spec bullets: collect the backticked file names from `examples/README.md` and assert set equality with `examples/*.ds`, both directions in the failure message.
