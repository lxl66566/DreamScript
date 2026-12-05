---
id: pkg-install-edges
description: The bundle constructor, the artifact load order, and the unserved taxonomy leave three edges unruled
status: done
priority: 2
type: decision
tags: [M7, pkg]
assignee: lane-r1-pkg
created_at: 2026-12-04T16:32:11.542518892Z
updated_at: 2026-12-04T21:24:12.022915303Z
done_at: 2026-12-04T21:24:12.022915303Z
---
Three edges the install doors leave unruled; every other seam of the bundle framing managed by `Store::install`/`Package::to_bytes`/`StoreProvider::unserved` was audited clean and is listed below.

1. `Package::new` (`crates/ds-pkg/src/package.rs`) collapses a duplicate source path silently: `members.insert(path, bytes)` keeps the last bytes while `source_count` counts every input, so two sources under one path frame a bundle carrying one of them and nothing reports the drop. The decoder refuses a duplicated member path, so the constructor is the one door that accepts the shape. Options: refuse with a new `BundleError` variant (public enum surface), or `debug_assert` the insert is fresh like the manifest serializer's caller-bug assertions. Unreachable from the shipped walks (`walk_sources` answers distinct paths, `dir_package` and `ds save` key by them), so this is a contract hole alone.

2. The artifact install path loads a library before its content pin validates it. `Graph::bound_modules` (`crates/ds-cli/src/package.rs`) calls `ds_ffi::Library::open(&store.artifact_path(hash))` and only then `store.load_artifact(hash)`, and `bind_one` (`crates/ds-cli/src/bind.rs`) repeats the order. The hash check therefore runs after the host loader has already mapped and initialized whatever bytes sit at the identity's path, so a drifted cache file is executed before it is refused. Swapping the two steps keeps every answer identical (both paths refuse with the read's message) and makes `validated before use` true for the artifact segment; the refusal it leaves is ordering alone, not a message.

3. `StoreProvider::unserved` (`crates/ds-pkg/src/provider.rs`) keeps one identity per demanded `(name, version)` while scanning the rows, so a store holding that pair at two identities (a `ds save` after a source edit lands the second, the store never evicts) names whichever row the directory read reached last in its refusal, and that identity can differ run to run. The single-row message is pinned by `a_pin_the_store_does_not_hold_names_the_installed_identity` (`crates/ds-pkg/tests/provider.rs`). Options: name every identity at the pair in ascending order, or keep the first row in that order.

## Verified clean (audit of the install/store paths)

- The store's write is temp-plus-rename inside the target's directory, and a refused rename drops the temp file: `a_refused_write_leaves_no_temp_beside_the_target` pins the refusal leaving the segment's entries alone.
- A model that frames no canonical bundle never lands: `Package::to_bytes` refuses the missing reserved member and `a_model_without_the_reserved_member_never_installs` pins the store refusal.
- A bundle decode refuses a duplicated member path, a member path outside the grammar, a member set out of ascending path order, and trailing bytes; the framing round-trips byte-identically (the fuzz leg's bundle face).
- A store-served or registry-served package declaring a path dep refuses (`OrphanPath`), a name demanded at both shapes refuses (`MixedDemand`), a name demanded at two directories refuses (`PathConflict`), and the settled graph's cycle check walks both shapes' edges (`a_path_dep_cycle_refuses`).
- A provider-fabricated pin cannot point a demand at content under another name or version: resolution validates the served manifest's name and version and refuses `HashMismatch` on the recorded content identity.
- The registry row join is name-grammar-gated before any filesystem join, so a traversal-shaped demand refuses at the grammar (`a_traversal_shaped_name_refuses_hard_at_the_join`); the only other name-to-path joins in the crate are the identity-named store files.
## Investigated (2026-12-05, lane-r1-sweep2)

Ground truth. Edge 1: `Package::new` (`crates/ds-pkg/src/package.rs:60`) keeps the last bytes per path while `source_count` (package.rs:52, 61) counts every input, and the decoder refuses the duplicate (`crates/ds-pkg/src/package.rs:173`). Every shipped door answers distinct paths: `walk_sources` (`crates/ds-pkg/src/dir.rs:152`) pushes each entry once under a canonical-visited set, `dir_package` keys by `/`-relative path (dir.rs:265), `ds save` rides the same walk (`crates/ds-cli/src/save.rs:232`), and two non-UTF-8 names folding to one lossy spelling refuse `BadPath` at the grammar gate (package.rs:58) before the insert repeats. Edge 2: `bind_one` (`crates/ds-cli/src/bind.rs:172`) and `Graph::bound_modules` (`crates/ds-cli/src/package.rs:1152`) call `ds_ffi::Library::open` before `Store::load_artifact` (bind.rs:181, package.rs:1162) recomputes the hash (`crates/ds-pkg/src/store.rs:271`), so a drifted cache file is mapped and its init code run before the refusal lands. Edge 3: `unserved` (`crates/ds-pkg/src/provider.rs:159`) overwrites `installed` at each `(name, version)` match over `Store::rows`' platform `read_dir` order (`crates/ds-pkg/src/store.rs:332`), so the named identity can differ run to run; the single-row message is pinned by `a_pin_the_store_does_not_hold_names_the_installed_identity` (`crates/ds-pkg/tests/provider.rs:348`).

Options. Edge 1: (a) a new `BundleError` variant refusing the duplicate; (b) `debug_assert!` the insert is fresh, like the manifest serializer's caller-bug assertions. Edge 2: (a) swap to validate-then-open; (b) leave the order. Edge 3: (a) collect every identity at the pair and name them ascending; (b) keep the first row in read order.

Recommendation. Edge 1: (b) — the shape is unreachable from every shipped door and the decoder already owns the public refusal, so a permanent enum variant spends surface on a state no caller can produce while the assert catches a future constructor bug at its own seam. Landing: `crates/ds-pkg/src/package.rs` only. Edge 2: (a) — the swap makes `validated before use` true and changes no answer (a missing file then answers `load_artifact`'s not-installed message, a drifted file the same `Disagreement`), so ordering is the only edit. Landing: `crates/ds-cli/src/bind.rs`, `crates/ds-cli/src/package.rs`. Edge 3: (a) — a content-addressed store's refusal must be reproducible across runs and machines, ascending order is the same canonical order the member framing already uses, and a deterministic message is the honest basis for any pin test. Landing: `crates/ds-pkg/src/provider.rs`.

## Ruled (2026-12-05, machine, coordinator)

All three edges adopt the recommendation: Package::new debug-asserts the fresh insert; bind_one and bound_modules validate then open, preserving the not-installed message path through load_artifact's refusal; unserved collects every unserved identity at the pair and names them ascending. The last-row answer dies.
## Landed (2026-12-05, lane-r1-pkg)

All three edges landed on lane/r1-pkg. `Package::new` debug-asserts the fresh insert before it keys the member. `bind_one` and `Graph::bound_modules` read and hash-validate the artifact bytes through `load_artifact` before `Library::open` maps them; the `--all` face's non-host rows (the ones the host install validation never selects) are the reachable missing-file path, and a missing row answers the not-installed refusal, not the loader's error. `unserved` collects every identity at the pair and names them ascending (`blake3:a, blake3:b`), the single-identity message unchanged. Pins: `the_unserved_refusal_names_every_identity_at_the_pair_ascending` (ds-pkg provider), `an_all_row_missing_from_the_store_refuses_before_the_loader` (ds-cli bind). Suites: ds-pkg 121 passed, ds-cli bind 32 passed. The manifest target-rows grammar sorts by triple, so a multi-target fixture must spell its rows ascending.
