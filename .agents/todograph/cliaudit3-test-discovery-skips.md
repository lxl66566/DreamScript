---
id: cliaudit3-test-discovery-skips
description: "ds test runs the flat tests/*.ds entries alone: a nested test, a wrong-extension file and a typo silently never run, and the run stays green"
status: done
priority: 2
type: decision
tags: [cli, audit-2026-12]
assignee: lane-clitest
created_at: 2026-12-04T07:57:38.462489683Z
updated_at: 2026-12-04T16:37:49.244790451Z
done_at: 2026-12-04T16:37:49.244790451Z
---
`ds test`'s selection (`discover` in `crates/ds-cli/src/test.rs`) is the flat `tests/*.ds` set: a `tests/nested/deep.ds`, a `tests/x.dsmod`, or a test file the author spelled with another extension never runs, prints no line, and the summary counts only what was discovered — so a green `test result: ok` is a statement about the discovered set alone. Nothing else in the verb filters: `--list` prints the same names on stdout and is the only window into the selection, `--run-one` is a hidden re-entry the runner spawns itself (it accepts any path, a root's `tests/` membership is not re-validated), and there is no name filter.

An absent `tests/` entry is the honest clean `no tests` (pinned); a `tests` path of another shape now refuses instead of answering that line (landed with this audit). The remaining calls are the author's: (a) recurse (the walk `ds save`/`ds info` already run) versus refuse a nested directory versus keep the flat rule and document it; (b) a `--filter <substring>` so a machine consumer can drive a subset without the hidden flag, or `--run-one` promoted to a hand surface with its own contract (a file outside `tests/` refuses?); (c) whether an undiscovered candidate (a non-`.ds` file under `tests/`) should warn once on stderr.

Pins wanted: one fixture per rule — a nested entry, a wrong-extension entry, a name-filtered run — so the selection can never widen or narrow silently.

## Landed (2026-12-04, lane testdisc)

Option (a) plus (b) landed: `discover` recurses the `tests/` tree under the member walk's policy (real subdirectories recurse, a directory link never expands, a `.ds` link joins only when it resolves to a file inside the tree), and every case is named by its `/`-separated path relative to `tests/` — the listing line, the per-test line, the failure fence, and the `--filter` match all read that one name, in ascending name order. The walk refuses what could never be a test instead of skipping it silently: a non-`.ds` file, an empty directory at any level, and a `.ds` link resolving outside. A `.dsmod` under `tests/` is refused rather than run because a test entry is a script source the re-entry composes with the package's own members, while a `.dsmod` is an already-compiled module: running one is `ds run <file.dsmod>`, and admitting it here would compile a bundle as a source entry with no defined session semantics.

`--filter <substring>` keeps the discovered relative names holding the substring and applies to `--list` and the run alike, so the listing is always the run set; a filter matching none of the discovered tests refuses (nonzero, naming the filter and the discovered count) in both modes, so a mistyped filter can neither stand for an empty green run nor for an empty listing. A root with no `tests/` entry keeps the bare `no tests` answer whatever the filter spells — there is no discovery to filter — while an existing but empty `tests/` refuses: the absent directory is the legitimate no-suite case, the empty one is a tree mistake the author can fix.

The hidden `--run-one` contract is unchanged and now stated at both its flag and its run path: it runs the script path it is given and never re-checks `tests/` membership, so a path outside `tests/` runs there too; only the runner's children drive it. Pinned in `crates/ds-cli/tests/test_cmd.rs`: `a_nested_test_runs_named_by_its_path_below_tests` (the `test_pkg_nested` fixture's nested entry runs and both names stay relative), `a_filter_selects_exactly_the_matching_cases`, `a_zero_match_filter_refuses_in_both_modes`, `an_absent_tests_entry_answers_no_tests_whatever_the_filter_spells`, `a_tests_entry_that_can_never_run_refuses` (misspelled extension, `.dsmod`, empty directory, each in run and `--list` mode), and `an_empty_tests_directory_refuses`; the existing listing, fence, summary, warm-cache, wedged-budget, and target-fold pins moved to the relative names, and the real_library conformance pin with them.

Residual: the filter is a plain substring on the relative name by design (no glob or regex); per-test parallelism stays a separate ask.
