---
id: ds-new-skeleton
description: "ds new writes only ds.pkg: no main.ds, tests/ layout, README, or .gitignore, so a fresh package is neither runnable nor testable without hand-written files"
status: done
priority: 3
type: task
tags: [pkg, dx]
assignee: lane-newskeleton
created_at: 2026-12-10T20:32:03.669369878Z
updated_at: 2026-12-11T20:03:48.004840478Z
done_at: 2026-12-11T20:03:48.004840478Z
---
Review finding #24: `ds new` writes only `ds.pkg`, so a fresh package is neither runnable nor testable without hand-written files. r3-scaffolding landed ds new/init/link with manifest-only scope (done); this card is the runnable-skeleton slice - an entry file, a tests/ layout, and README/.gitignore - kept consistent with whatever model test-main-composition-model settles for the test layout. P3.

**2026-12-12 — machine ruling (lane-newskeleton):** `ds new` writes the runnable skeleton beside the canonical manifest; `ds init`/`ds link` stay manifest-only (they adopt directories that may already hold sources). Skeleton: `main.ds` with a value-less `fn main {}` — unit answer, exit 0 silent, no cute output — under a two-line doc comment stating the verdict semantics; `tests/example.ds` one test folding top-level statements beside the package's members (`import @std (assert_eq_int)` then `assert_eq_int(2 + 2, 4, "arithmetic holds")`; the merged reading serves the import, no dep row); `.gitignore` = `*.dsmod`, the only in-tree artifact shape a tree can accumulate (`$DS_CACHE` defaults out-of-tree and the manifest is the lockfile, so no cache dir name or lock row belongs); `README.md` three lines naming the layout and the two commands. Every generated file is `ds fmt`-clean and the fresh package runs and tests cold (`ds run .` silent green, `ds test .` one green test, own guarded cache). Pins: `new_writes_the_runnable_skeleton` (exact bytes and file set) and `a_fresh_package_runs_and_tests_cold` (run/fmt-check/test green cold); scaffold 18 green, neighbor batches package/run/test_cmd/testent/cli_package_root 197 green, clippy -p ds-cli clean.
