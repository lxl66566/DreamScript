---
id: ambient-headname-binder-leak
description: A private enum head sharing an ambient member-match binder's name leaks DS4017 into that arm through the head-arm override path
status: in_progress
priority: 2
type: task
tags: [check, diag]
assignee: lane-headname
created_at: 2026-12-07T03:23:58.792584107Z
updated_at: 2026-12-07T20:28:21.955964255Z
---
Found 2026-12-07 by lane/nonecase's ambient probe, held out of that lane's gate as an orthogonal face.

Probing the declaration-time none gate with a user file `enum e { none(int) }` under the ambient leaves 3 diagnostics pointing at std/ambient.ds:2847 (DS4017/DS2002), all at the json encode impl's `e => { e }` member-match arm (the source row is crates/ds-stdlib/src/json.ds:710, in the composed ambient served to the checker). The user's private enum head name `e` collides with that arm's binder, and the head-arm override path resolves the binder to the user's private enum, dragging its case set into the ambient arm's check and refusing the ambient's own code as private use. The regression pin in crates/ds-cli/tests/check.rs works around it by naming the probe's head `opt`.

A head name is a user file's private namespace; it must not leak into another file's binder resolution. Direction to settle: scope the head-arm override to binders whose scrutinee the owning file's own declarations can reach, or gate the privacy read at the override's resolution seam.
