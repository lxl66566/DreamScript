---
id: nonecase-decl-ambient-flood
description: "A payloaded enum case named none refuses only at construction: the declaration alone poisons the ambient check, flooding 136 foreign-file diagnostics"
status: done
priority: 2
type: task
tags: [check, diag]
assignee: lane-nonecase
created_at: 2026-12-06T21:56:25.42089178Z
updated_at: 2026-12-07T03:23:55.308252614Z
done_at: 2026-12-07T03:23:55.308252614Z
---
Fresh-eyes audit lane/fmtaud probe, 2026-12-07.

A bare script file holding only `enum e { none(int) }` passes its own file's check with no diagnostic, and the default (ambient) check then floods the report with 136 diagnostics that all point into std/ambient.ds (102 DS2001 unsolvable `... | none` return types and unwrap_or receivers, 11 DS4017, DS2002s), none at the user's line. The registered code for exactly this shape, DS2022, never fires: its single mint is the construction seam (crates/ds-check/src/type_of/call/case.rs:207), so the declaration alone is accepted, the payloaded `none` case claims the predeclared `none` atom's name, and every ambient union spelled `t | none` stops solving.

Probe (ds check of a one-line file): rc=1, zero diagnostics in the user file, all excerpts in std/ambient.ds. Contrast: `const z = none(5)` at a construction site refuses DS2022 with a clean label at the call. A bare `enum e { none }` stays clean.

Direction: refuse the payloaded `none` case at the declaration's own mint (DS2022 at the case span, same rationale the construction seam states), so the poisoned universe never forms. Full battery evidence: 26 + 117 diagnostics across the ds check probes and the conformance corpus validated well-formed in json mode with no duplicated spans; this flood is the one shape whose labels all point outside the offending construct.

Landed 2026-12-07, lane/nonecase. The gate sits at collection (the enum case loop in ds-check's resolve/package.rs): a payloaded case named `none` refuses DS2022 at its own span before the def claims the case namespace, and the flood drops 136 -> 3. The residual 3 is the orthogonal head-name face (carded as ambient-headname-binder-leak); the tag-side family is carded as none-tag-family-flood.
