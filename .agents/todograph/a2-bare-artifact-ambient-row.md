---
id: a2-bare-artifact-ambient-row
description: "A root with no @std import builds a dsmod whose bare run never serves its deps: the shared-dep fold's ambient component is None at the walk, Some at every fill"
status: done
priority: 1
type: task
tags: [M7, M, correctness]
created_at: 2026-12-02T21:14:47.66451995Z
updated_at: 2026-12-02T21:44:27.48132244Z
done_at: 2026-12-02T21:44:27.48132244Z
---
Current state (audited 2026-12-03 against worktree `audit-mt2` tip `557979cc`, probed through its built `ds` over a private DS_CACHE with clean-cache reruns): a package root that uses the composed ambient but imports no `@std` face builds fine and runs fine from source — and its built dsmod can never run bare. `ds run app.dsmod` refuses "the artifact `app` links `@liby` at content hash ..., and no compiled module serves it; run or build the package beside its manifest once under this toolchain to cache the linked members" — the advice is exactly what the user already did, and doing it again never serves the dep.

Repro (clean DS_CACHE each side; package root `app/` with `ds.pkg` naming one path dep `@liby` and an entry that imports only `@liby` and calls the composed ambient's `println`/`str`):

```
import @liby (through)
fn main() -> () { println(str(through(3))) }
```

- `ds build app.ds --out app.dsmod` exits 0; the artifact's dep table carries `@liby` (and transitives) and no `@std` row (the root spells no `@std` import, so the writer records none).
- `ds run app.dsmod` refuses with the unserved-dep error; `DS_RUN_CACHE_DEBUG=1` shows the shared-key demand landing on a path no fill ever wrote.
- Adding `import @std/io` to the same root, wiping the cache, rebuilding, and running the artifact answers correctly end to end — the only delta is the dep row the import adds.

Cause / owning site: the two sides of the shared-dep fold disagree on the ambient component. Every fill writes under a cache handle whose `dep_ambient` is `Some(ambient_identity(identities, false))` — `fill_shared_dep_tier` (`crates/ds-cli/src/build.rs:104-112`) and the package run's walk store — while the bare artifact's walk derives that component from the artifact's own `@std` dep row alone: `bare_ambient_identity` (`crates/ds-cli/src/run.rs`, the `deps.get("@std")` match) answers `None` when the row is absent, and `shared_dep_key` folds `dep_ambient` (`crates/ds-cli/src/run_cache.rs:543`), so `None` folds a different digest than every `Some(...)` fill wrote. The row is absent exactly when the root spells no `@std` import — a mainline package shape (the ambient still composes and its faces still answer in the root's own compile). A `--no-ambient` build happens to match (`None` both sides), which is why the hole hides from the no-ambient paths.

Next slice: derive the bare walk's ambient component from something every build records — fold the ambient identity into the artifact header (a v-bump), or record the ambient dep row unconditionally for ambient-composed package roots (the writer's dep table then matches the fixtures' `@std` row), or key the shared tier ambient-free and let the module's own bytes validate the world. Whatever lands, pin it with a root-without-`@std`-import fixture built and run bare under a clean cache (the existing suite's roots all spell `import @std/io`, which is why the hole stayed green).
Landed (2026-12-03, lane/bare-ambient, a2d70513 on main base b89e2008): shape (a) — the writer records the row. `ds build` (`crates/ds-cli/src/build.rs`, `with_ambient_dep_row`) appends the composed ambient's dep row to every ambient-composed package artifact that spells no `@std` link — the graph's own bundle identity when the manifest declares the dep, the merged identity otherwise — the exact row `bare_ambient_identity` reads and both serve seams (`serve_linked_artifact_dep`, `Graph::serve`) and `validate_links` already answered, so fill and walk derive the same shared-dep key from one recorded fact and the Some/None disagreement cannot rot back. `run.rs::merged_ambient_identity` became `pub(crate)`, the one definition of the merged hash. A `--no-ambient` build stays row-absent on both sides; no wire-format change (dep rows are existing format), the two checked-in dsmods reseated header-only at each final base (payloads byte-identical through both the pre-rebase and post-rebase reseats). Pins: `crates/ds-cli/tests/bare_ambient_artifact.rs` (bare root build+run end to end over a clean cache with shared-hit counts, the spelled-import twin, the no-ambient row-free keying); package.rs's three exact-dep-table pins reseated to expect the ambient row. ds-cli suite 752/752, clippy `-D warnings` green, `build_identity_watch` fresh-fold green.
