---
id: probe-import-as-std-silent
description: import @std/io as x parses and checks clean but binds nothing; the alias's first use refuses DS2004 far from the silent row
status: done
priority: 3
type: task
tags: [check, diag]
assignee: lane-cancelpay
created_at: 2026-12-07T20:39:34.011550839Z
updated_at: 2026-12-07T21:48:52.964577783Z
done_at: 2026-12-07T21:48:52.964577783Z
---
Fresh-eyes probe lane-probe, 2026-12-08, prebuilt ds (main, pre-fix binary).

`import @std/io as x` parses and checks clean but binds nothing: the alias spelling is accepted on a reserved-package module row with no diagnostic at the row, and the first use of `x` refuses DS2004 unknown name far from the cause.

Repro (ds check): `import @std/io as x` — rc=0, no diagnostic. Adding `x.println("hi")` refuses DS2004 `x` at the use. The tutorial documents the `as` alias for package path rows (`import acme/pipeline/io as pio`), so the spelling is real and its silence on the reserved `@std/<module>` row form is the face.

Expected: either the alias binds the module's surface for @std rows too, or the row refuses DS-something at the import naming the unsupported spelling.

Machine ruling (machine-made, lane-cancelpay, 2026-12-08): the alias spelling on a merged-ambient `@std` row refuses at the import row's own span (DS4021 ImportUnsupportedShape) when no surface serves the row — the gate sits in the resolver's merged-ambient import block beside the `pub import @std` refusal, reading the link pass's own records so served rows keep their binding: a linked-served row skips through the file's linked table, a graph-merged row skips through the modules table's span record, and the plain (alias-free) merged row stays declarative-clean with its names resolving bare. Session fact the pin documents: the check verb serves no import graph at all (query path, resolve_package), so the row refuses there, while the run session composes the implicit `@std` graph whose merged surface serves the row — the alias binds and the qualified call keeps running; the verbs disagree exactly as far as they already disagreed over every served import face. Reserved-package ambient-shared bindings (plain `import @std/<module>` rows) stay legal everywhere. Landed e9e18bda: the gate (resolve/file.rs), a resolve.rs pin (the row refusal plus the plain row clean), and a conformance pin (check DS4021 at the row span, run serving the alias, the plain row legal both verbs). ds-check + ds-cli + ds-lsp nextest 1801/1801 green.
