---
id: probe-import-as-std-silent
description: import @std/io as x parses and checks clean but binds nothing; the alias's first use refuses DS2004 far from the silent row
status: in_progress
priority: 3
type: task
tags: [check, diag]
assignee: lane-cancelpay
created_at: 2026-12-07T20:39:34.011550839Z
updated_at: 2026-12-07T21:11:32.411316981Z
---
Fresh-eyes probe lane-probe, 2026-12-08, prebuilt ds (main, pre-fix binary).

`import @std/io as x` parses and checks clean but binds nothing: the alias spelling is accepted on a reserved-package module row with no diagnostic at the row, and the first use of `x` refuses DS2004 unknown name far from the cause.

Repro (ds check): `import @std/io as x` — rc=0, no diagnostic. Adding `x.println("hi")` refuses DS2004 `x` at the use. The tutorial documents the `as` alias for package path rows (`import acme/pipeline/io as pio`), so the spelling is real and its silence on the reserved `@std/<module>` row form is the face.

Expected: either the alias binds the module's surface for @std rows too, or the row refuses DS-something at the import naming the unsupported spelling.
