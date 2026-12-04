---
id: paudit-examples-readme-list
description: examples/README.md's per-example list is unpinned; a renamed example leaves a stale row
status: done
priority: 3
type: task
tags: [M9, S, docs, gated]
created_at: 2026-12-04T07:43:28.522919069Z
updated_at: 2026-12-04T10:49:08.848562295Z
done_at: 2026-12-04T10:49:08.835298788Z
---
`examples/README.md` carries one bullet per example with its surface description, and the docs claim "all gated end to end by `crates/ds-cli/tests/examples.rs`". The gate (`every_example_has_a_gate`) only asserts that each `examples/*.ds` has a test in the suite: a removed example leaves its README bullet stale, and a new example needs no row, so the one reader-facing list of the examples drifts silently.

`conformance/README.md` has exactly this gate (`the_readme_file_list_names_every_corpus_file`, the table's first column against `conformance/*.ds` plus the `library/` staging). Mirror it over the spec bullets: collect the backticked file names from `examples/README.md` and assert set equality with `examples/*.ds`, both directions in the failure message.

## Partial finding 2026-12-04 (lane docsresidual)

The gate belongs beside `every_example_has_a_gate` in `crates/ds-cli/tests/examples.rs`, which this lane's file ownership excludes, so it is carded rather than landed. The shape is the conformance README gate's (`the_readme_file_list_names_every_corpus_file`, `crates/ds-cli/tests/conformance_readme.rs`): collect the backticked `.ds` names from `examples/README.md`'s per-example bullets and assert set equality with `examples/*.ds`, naming the missing row and the stale row in both failure messages. Widen the assertion to the same file set the `ds-fmt` CI leg collects (`git ls-files 'examples/*.ds'`) if a nested example directory ever lands.

## Landing 2026-12-04 (lane readmelist)

Landed in the tip commit `test(ds-cli): the examples README bullet list is one set with the files`: `crates/ds-cli/tests/examples.rs::the_readme_lists_every_example_file` reads the backticked names off `examples/README.md`'s bullets and asserts set equality with `examples/*.ds`, naming the example without a bullet and the bullet without a file in both directions. The README's 28 bullets already matched the 28 files, so no row reseated; the missing-bullet and stale-bullet directions each red on a hand probe (reverted), and the full `--test examples` run stays 32/32 green.
