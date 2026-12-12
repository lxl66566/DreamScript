---
id: scripting-stdlib-gaps
description: "Finding #22 residue: no argument parser (flags are hand-written loops), no map entry API (increment needs m.get(k).unwrap_or(0)+1), join is list[string]-only"
status: open
priority: 3
type: task
tags: [std, dx]
created_at: 2026-12-10T20:31:52.225171097Z
updated_at: 2026-12-10T20:31:52.225171097Z
---
Review finding #22's non-path remainder, section 5.1 evidence: no argument parser so flags are hand-written loops; map increment is `m[k] = m.get(k).unwrap_or(0) + 1` with no entry API; `join` exists only for `list[string]`, so the common join-transformed-numbers line needs a second map to `str`. Folded into one card because each is a small @std member or convention add with no lowering face; the path family of the same finding has its own card (path-fs-helpers). P3.
