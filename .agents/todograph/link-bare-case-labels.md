---
id: link-bare-case-labels
description: Bare case labels over a linked enum refuse DS2004+DS2002 dupes at the consumer; only qualified spellings cross, bare unit arms resolve
status: in_progress
priority: 2
type: task
tags: [link, diag]
assignee: lane-barecase
created_at: 2026-12-07T22:02:23.140428811Z
updated_at: 2026-12-07T22:51:50.077985022Z
---
Minimal repro: probes/lane-linkprobe/a1-tags-ok/bare-labels-adv (app imports @tagkit's `shake` enum; producer in ../tagkit, worktree r1-docs, ds built 2026-12-08).

Observed at the consumer over a LINKED enum: bare struct-payload pattern `boom { code, msg }` refuses DS2004 unknown pattern; bare construction `boom(code: 3, msg: "x")` refuses DS2004 unknown name + DS2002 not-a-value (two diagnostics per site); bare unit value `fine` in a typed argument refuses DS2004+DS2002 with a self-referential note ("did you mean `fine`? replace with `fine` at <same span>"). 5 diagnostics for 3 spellings. The same three spellings check clean in one file (ds check solo, exit 0). Bare unit labels DO resolve type-directed in match arms over the linked scrutinee (`fine => 0` clean, probes/lane-linkprobe/a3-tagmatch-adv) — the inconsistency is the face: arm-position bare unit resolves while value/constructor/pattern bare spellings refuse, and the qualified spellings (shake::boom { code, msg }, shake::boom(code: 3, msg: "x"), tree::leaf) all serve.

Expected: either the type-directed bare-label resolution that serves arms extends to the other positions over a linked head's own cases, or the refusal is one truthful diagnostic per site (and the did-you-mean note never names its own span). rev-qualified-case-ctor landed the qualified side 2026-12-01 with the note "bare case labels work wherever the faces need them" — this probe shows the bare side does not hold at consumers.
