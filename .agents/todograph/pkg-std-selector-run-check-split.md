---
id: pkg-std-selector-run-check-split
description: "`import @std/io (println)` passes `ds check` but refuses under a bare `ds run`: the run path's implicit @std graph validates the member selector"
status: done
priority: 1
type: task
tags: [M7, S, package, session-composition]
created_at: 2026-12-03T18:20:00.000000000Z
updated_at: 2026-12-03T18:06:00.000000000Z
done_at: 2026-12-03T18:06:00.000000000Z
---
Found by the pkg-audit probes over a fresh binary (the checked-in ambient and std dsmods were reseated locally to probe HEAD, which is mid-round).

Minimal source, no `ds.pkg` beside it:

```
import @std/io (println)

fn main() -> () {
println("hi")
}
```

- `ds check <file>` exits 0.
- `ds run <file>` exits 1 with `error[DS4019]: 'io' names no member of the linked package`, pointing at the selector.
- The whole-package spelling `import @std (println)` runs clean, so the disagreement is the selector alone.

Cause: the run path's manifest-free script resolves `package::implicit_std_graph()`, whose `MemberSets::ImplicitStd` makes `Graph::declares_std()` true, so `package.rs::surface_of` takes the linked branch and matches the selector against the std bundle's member file stems (`std/ambient`, `std/codec`, ...); no bundle member is named `io`. `ds check` composes the merged ambient, where `ImportSurface::Merged` ignores the selector entirely (`@std/whatever` is accepted there, and refused by `ds run`).

The run side looks like the deviation from the one-composition ruling (2026-12-01: every entry session, the run path's manifest-free script included, composes the merged ambient, where `@std` selections bind the compile's own names); the corpus stages `import @std/io (println)` as a typecheck item under `ds check` (`conformance/visibility_surface.ds`), and `@std/io` is the spelling the tutorial and every manifest root without an `@std` row use. Fix shape: serve the reserved package's import surface in the script session the merged way (or validate the selector in both sessions the same way) — a session-composition decision, not a local patch, so no lane should land it from an audit.

Closed 2026-12-03 (lane/std-selector). The run side was the deviation. `Graph::surfaces` now takes the ambient shape the compile registers, and `surface_of` serves an `@std` import linked only for a shrunk-core registration over a graph that resolved `@std`: every merged registration (the manifest-free script, `ds test`'s re-entry, `ds check`, the REPL) binds the selector against the compile's own merged namespace, so the member segment is decorative and the selection alone validates — the one composition, no surface change. `ds run` now accepts `import @std/io (println)` and answers `hi`, exactly `ds check`'s verdict, while a declaring package graph still refuses it (`the_std_linked_surface_tiers_refuse`, the `pkg-std-merged-selectors` end state). Pinned by `crates/ds-cli/tests/check_reading_parity.rs`: the same source through check, run and the REPL accepts the selector and refuses an unknown selection with one DS4019 naming the selection; `crates/ds-cli/tests/package.rs` pins the merged segment as decorative. The change re-keys the checked-in dsmods at the header alone (payload byte-identical); the round's final reseat lands them.

Superseded in part 2026-12-03 (lane/csv-refusal): the decorative member segment was a silent fallback and is validated now. The merged reading refuses an `@std/<module>` segment naming no public module of the reserved package (`ds_stdlib::STD_MODULES`), with DS4019 naming it on every entry session; the selection still validates against the compile's own merged namespace, so `@std/io (println)` keeps binding. `pkg-std-merged-selectors` records the table and the open declaring-graph half.
