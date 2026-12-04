---
id: pkg-std-merged-selectors
description: "A declaring graph serves `@std/<module>` selectors through the reserved package's module table: the row resolves to the bundle member carrying the face"
status: done
priority: 2
type: task
tags: [M7, M, package, linked-surface]
created_at: 2026-12-03T18:20:00Z
updated_at: 2026-12-04T09:41:04.761736498Z
done_at: 2026-12-03T20:00:00Z
---
The declared end state behind two spellings that only work on one side of the reading split.

A manifest declaring `[deps] @std` takes the linked surface. `package.rs::surface_of` selects a member by matching the import's second segment against the std bundle member file stems (`std/ambient.ds`, `std/codec.ds`, `std/datetime.ds`, `std/error.ds`, `std/bodied.ds`, `std/std_members.ds`), so:

- `import @std/io (println)` refuses `DS4019 'io' names no member of the linked package`,
- `import @std/ambient (println)` refuses the same way (the stem keeps its `std/` prefix, so no `@std/<x>` spelling can ever match),
- `import @std (println)` links the whole bundle and works.

A manifest without the row keeps the merged reading, where the selector is decorative and `@std/io` works — this is how every shipped package fixture composes (crates/ds-cli/tests/package.rs ROOT_SOURCE, bare_ambient_artifact.rs, the docs' examples), which is why the gap goes unseen. Cost to a user today: adding the `@std` pin to a working package breaks every `@std/<module>` import in it, and the end state where a declaring graph serves the migrated members by module name (`@std/json`, `@std/codec`) has no spelling at all. Making the linked surface accept the merged selector names is a linked-surface contract change of its own, not a local fix.

**Merged half resolved 2026-12-03 (lane/csv-refusal).** The merged reading no longer keeps the selector decorative: `ds-stdlib` carries the reserved package's public module table (`STD_MODULES`: `io` names the core member's world/console face, `json`/`codec`/`datetime`/`error` their own faces), and every merged front end — `ds run`, `ds check`, `ds dev`, the REPL — refuses an `@std/<module>` segment naming no row with DS4019 naming it (the tutorial fence's `@std/csv` restored), while `@std/io (println)` and `import @std (...)` keep binding. The run path refuses through `ImportSurface::NoSuchModule`; the query front ends build no surfaces and append `package::std_module_refusals`. The declaring-graph half landed 2026-12-03 (lane/std-declaring), below.

**Declaring half resolved 2026-12-03 (lane/std-declaring).** A shrunk-core compile over a graph that resolved `@std` now translates an `@std/<module>` segment through `STD_MODULES` to the bundle member the row names, and the selection validates against that member's exported entries exactly as the whole-package link does. `@std/io (println)` and `@std/json (json)` therefore bind at a declaring root; both rows name the core member, whose source composes the json face (the table's `file` column means the bundle member where the declarations live, so a later un-merge moves the row, not the contract). `@std/io (to_json)` binds where that member carries the json face, proving the file resolution never narrows the selection to the module spelling. A segment the table does not carry keeps the link's DS4019 naming it. Pinned by `the_std_module_selectors_bind_at_the_declaring_root` in `crates/ds-cli/tests/package.rs` (both module spellings bind, the member grain, the whole-package spelling unchanged, `@std/csv` refuses); `the_std_linked_surface_tiers_refuse` drops its retired `member-selector` row. The change re-keys the checked-in dsmods at the header alone (payload byte-identical, no reseat).
Appended 2026-12-04 (lane/saveaudit): the declaring half retired `ds save` generation's mutual-exclusion refusal — a tree spelling the reserved package both ways now pins `@std` from the whole-package import and saves, the selector binding through `STD_MODULES`, while a selector-only tree still records no row (the row would switch the compile to the shrunk core and demand imports for every bare migrated name the merged reading reaches). Pinned by `both_reserved_package_spellings_save_and_run` and `a_member_selector_std_import_generates_no_dep_row` in `crates/ds-cli/tests/save.rs`.