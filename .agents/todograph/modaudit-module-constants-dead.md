---
id: modaudit-module-constants-dead
description: The dsmod module-level constants section is a locked payload no producer fills and no consumer reads
status: open
priority: 3
type: task
tags: [ds-mod, format]
assignee: lane-modaudit
created_at: 2026-12-04T07:31:30.699719661Z
updated_at: 2026-12-04T07:31:30.699719661Z
---
Fresh audit of the module format (lane/modaudit).

`Module::constants` / `Module::with_constant` are the only producers of the dsmod-mandatory `constants` section, and nothing in the workspace calls either: the lowering pools constants per function (`Function::constants`, one pool per body), and the loader's `build` reads names, deps, chains, spans, and the function table but never the module-level pool. Every checked-in artifact therefore carries `uleb 0` behind a directory row, and the section is a locked format surface with no consumer, which a format-version bump has to reason about whenever the pool's encoding moves (the `Bound` and FuncRef kinds landed for a section nothing reads).

Proposed slice: decide between retiring the section in a format v7 (with the reader accepting v6's empty row) or routing a real module-wide pool through it (an artifact-wide interned string pool would shrink per-function rows on the cold path). Either way the decision is a format ruling first, not an edit.
