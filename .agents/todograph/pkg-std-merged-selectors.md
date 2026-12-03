---
id: pkg-std-merged-selectors
description: "A declaring graph cannot serve `@std/<module>` selector imports: the linked surface matches bundle member file stems only, so the merged spellings refuse"
status: open
priority: 2
type: task
tags: [M7, M, package, linked-surface]
created_at: 2026-12-03T18:20:00.000000000Z
updated_at: 2026-12-03T19:30:00.000000000Z
---
The declared end state behind two spellings that only work on one side of the reading split.

A manifest declaring `[deps] @std` takes the linked surface. `package.rs::surface_of` selects a member by matching the import's second segment against the std bundle member file stems (`std/ambient.ds`, `std/codec.ds`, `std/datetime.ds`, `std/error.ds`, `std/bodied.ds`, `std/std_members.ds`), so:

- `import @std/io (println)` refuses `DS4019 'io' names no member of the linked package`,
- `import @std/ambient (println)` refuses the same way (the stem keeps its `std/` prefix, so no `@std/<x>` spelling can ever match),
- `import @std (println)` links the whole bundle and works.

A manifest without the row keeps the merged reading, where the selector is decorative and `@std/io` works — this is how every shipped package fixture composes (crates/ds-cli/tests/package.rs ROOT_SOURCE, bare_ambient_artifact.rs, the docs' examples), which is why the gap goes unseen. Cost to a user today: adding the `@std` pin to a working package breaks every `@std/<module>` import in it, and the end state where a declaring graph serves the migrated members by module name (`@std/json`, `@std/codec`) has no spelling at all. Making the linked surface accept the merged selector names is a linked-surface contract change of its own, not a local fix.

**Merged half resolved 2026-12-03 (lane/csv-refusal).** The merged reading no longer keeps the selector decorative: `ds-stdlib` carries the reserved package's public module table (`STD_MODULES`: `io` names the core member's world/console face, `json`/`codec`/`datetime`/`error` their own faces), and every merged front end — `ds run`, `ds check`, `ds dev`, the REPL — refuses an `@std/<module>` segment naming no row with DS4019 naming it (the tutorial fence's `@std/csv` restored), while `@std/io (println)` and `import @std (...)` keep binding. The run path refuses through `ImportSurface::NoSuchModule`; the query front ends build no surfaces and append `package::std_module_refusals`. The declaring-graph half below stays open: the linked surface still matches bundle file stems alone, so `@std/io` refuses at a declaring root and the merged module names have no linked spelling yet.
