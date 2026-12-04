---
id: cliaudit3-test-discovery-skips
description: "ds test runs the flat tests/*.ds entries alone: a nested test, a wrong-extension file and a typo silently never run, and the run stays green"
status: open
priority: 2
type: decision
tags: [cli, audit-2026-12]
assignee: lane-clitest
created_at: 2026-12-04T07:57:38.462489683Z
updated_at: 2026-12-04T07:57:38.462489683Z
---
`ds test`'s selection (`discover` in `crates/ds-cli/src/test.rs`) is the flat `tests/*.ds` set: a `tests/nested/deep.ds`, a `tests/x.dsmod`, or a test file the author spelled with another extension never runs, prints no line, and the summary counts only what was discovered — so a green `test result: ok` is a statement about the discovered set alone. Nothing else in the verb filters: `--list` prints the same names on stdout and is the only window into the selection, `--run-one` is a hidden re-entry the runner spawns itself (it accepts any path, a root's `tests/` membership is not re-validated), and there is no name filter.

An absent `tests/` entry is the honest clean `no tests` (pinned); a `tests` path of another shape now refuses instead of answering that line (landed with this audit). The remaining calls are the author's: (a) recurse (the walk `ds save`/`ds info` already run) versus refuse a nested directory versus keep the flat rule and document it; (b) a `--filter <substring>` so a machine consumer can drive a subset without the hidden flag, or `--run-one` promoted to a hand surface with its own contract (a file outside `tests/` refuses?); (c) whether an undiscovered candidate (a non-`.ds` file under `tests/`) should warn once on stderr.

Pins wanted: one fixture per rule — a nested entry, a wrong-extension entry, a name-filtered run — so the selection can never widen or narrow silently.
