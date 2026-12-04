---
id: pkg-install-edges
description: The bundle constructor, the artifact load order, and the unserved taxonomy leave three edges unruled
status: open
priority: 2
type: decision
tags: [M7, pkg]
assignee: lane-pkgfinal
created_at: 2026-12-04T16:32:11.542518892Z
updated_at: 2026-12-04T16:32:11.542518892Z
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