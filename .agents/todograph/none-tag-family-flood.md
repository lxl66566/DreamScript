---
id: none-tag-family-flood
description: "tag none, tag none { x: int }, and tag none(int) poison the ambient like the enum case did (59/176/177 diagnostics); the gate covers enum cases only"
status: open
priority: 2
type: task
tags: [check, diag]
created_at: 2026-12-07T03:24:01.673511243Z
updated_at: 2026-12-07T03:24:01.673511243Z
---
Found 2026-12-07 by lane/nonecase's CLI probes, measured with the declaration-time gate landed.

The same namespace poisoning the none enum case had is reachable through tag declarations: `tag none` floods the ambient check with 59 diagnostics, `tag none { x: int }` with 176, and `tag none(int)` with 177, all pointing into the ambient's own files, none at the user's line. The tags claim the predeclared `none` atom's name, flipping every `none` sentinel and stopping the ambient's `t | none` unions from solving.

The landed DS2022 gate covers only enum cases (the case loop in ds-check's resolve/package.rs). The tag declaration path needs the same reserved-label reading: a tag spelling `none` refuses at its own span. The bare `tag none` face needs a separate ruling on whether restating the unit atom as a tag stays transparent the way a bare case does.
