---
id: modaudit-module-constants-dead
description: The dsmod module-level constants section is a locked payload no producer fills and no consumer reads
status: done
priority: 3
type: task
tags: [ds-mod, format]
assignee: lane-mod-consts
created_at: 2026-12-04T07:31:30.699719661Z
updated_at: 2026-12-05T22:33:48.502771099Z
done_at: 2026-12-05T22:33:46.018292255Z
---
Fresh audit of the module format (lane/modaudit).

`Module::constants` / `Module::with_constant` are the only producers of the dsmod-mandatory `constants` section, and nothing in the workspace calls either: the lowering pools constants per function (`Function::constants`, one pool per body), and the loader's `build` reads names, deps, chains, spans, and the function table but never the module-level pool. Every checked-in artifact therefore carries `uleb 0` behind a directory row, and the section is a locked format surface with no consumer, which a format-version bump has to reason about whenever the pool's encoding moves (the `Bound` and FuncRef kinds landed for a section nothing reads).

Proposed slice: decide between retiring the section in a format v7 (with the reader accepting v6's empty row) or routing a real module-wide pool through it (an artifact-wide interned string pool would shrink per-function rows on the cold path). Either way the decision is a format ruling first, not an edit.

Machine ruling (2026-12-06): the section leaves the layout, in a fresh format revision. The version policy permits it: the format is repo-internal with no external consumer, every reader refuses any version byte but its own, and each past layout change has been an in-place `FORMAT_VERSION` bump with the checked-in artifacts regenerated through the established generators (v5 to v6 in commit b02d5455). No queued card plans a module-constants producer (`todograph list | rg -i const` answers only this card and an unrelated comptime-diagnostics card), so there is no near-term producer the bytes could serve, and reserved bytes that mean nothing mislead every future reader of the layout doc. Machine-made, 2026-12-06.

Landed (2026-12-06, lane mod-consts): dsmod format v7 (`FORMAT_VERSION = 7`) drops the module-level constants section and retires its directory wire tag 1 — `SectionKind::Constants` and `Module::constants`/`with_constant` are gone; the locked constants-pool encoding lives on unchanged in every function record's own pool. A stale v6 artifact refuses at the version byte naming the supported revision (DS4003), and the same directory re-stamped to v7 refuses the retired kind byte as an unknown section kind (DS4008); both doors pinned in `crates/ds-mod/tests/corruption.rs::a_stale_v6_constants_section_artifact_refuses`, and the module-level-pool fixtures re-homed onto function pools. Regenerated: the fuzz seed corpus and the section-row-swap reproducer (`fuzz/tools/gen_dsmod_seeds.rs`, seeds now v7), and the checked-in `ambient.dsmod`/`std.dsmod` pair through the gen examples (the artifact identity folds the format version by design, so the pair re-keyed). Suites green: ds-mod + ds-stdlib (123 tests), ds-cli artifact gates (std/ambient serve, miss matrix, identity folds, dsi_surface), ds-vm loader.