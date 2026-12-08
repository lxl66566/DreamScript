---
id: ambient-headname-binder-leak
description: A private enum head sharing an ambient member-match binder's name leaks DS4017 into that arm through the head-arm override path
status: done
priority: 2
type: task
tags: [check, diag]
assignee: lane-headname
created_at: 2026-12-07T03:23:58.792584107Z
updated_at: 2026-12-07T20:40:48.951681611Z
done_at: 2026-12-07T20:40:48.951681611Z
---
Found 2026-12-07 by lane/nonecase's ambient probe, held out of that lane's gate as an orthogonal face.

Probing the declaration-time none gate with a user file `enum e { none(int) }` under the ambient leaves 3 diagnostics pointing at std/ambient.ds:2847 (DS4017/DS2002), all at the json encode impl's `e => { e }` member-match arm (the source row is crates/ds-stdlib/src/json.ds:710, in the composed ambient served to the checker). The user's private enum head name `e` collides with that arm's binder, and the head-arm override path resolves the binder to the user's private enum, dragging its case set into the ambient arm's check and refusing the ambient's own code as private use. The regression pin in crates/ds-cli/tests/check.rs works around it by naming the probe's head `opt`.

A head name is a user file's private namespace; it must not leak into another file's binder resolution. Direction to settle: scope the head-arm override to binders whose scrutinee the owning file's own declarations can reach, or gate the privacy read at the override's resolution seam.

Landed 2026-12-08 by lane-headname at 0b4e860e (worktree r1-headname, lane/r1-headname). Ruling (machine): scoped the head-arm override through a shared reachability predicate — Package::vis_serves(def, file) (private defs serve their defining file alone) — applied at the override's three resolution reads: resolve-side arm_tag (resolve/file.rs), checker-side unit_pattern_atom and enum_head_case_atoms (type_of/pattern.rs). An unreachable def keeps the arm label its binder reading; same-file and pub cross-file head coverage unchanged; explicit path patterns stay uses with their honest use-site gate. Root cause: the override read the shared namespace without the privacy gate, so a user file's private def named like an ambient member-match arm's binder resolved that arm as a def use. Repro before (enum e { none(int) }, head e colliding with json.ds's e => { e } arm): 3 diagnostics pointing at std/ambient.ds:2847 — DS4017 x2 (arm label + arm body) and DS2002 (type used as a value) — beside the honest DS2022 at the user line; after: only the DS2022 at probe.ds remains, zero diagnostics into ambient files. Generic-head (enum e[T]) and struct-head variants flooded the same arm (DS4017/DS2045/DS2002); both now check clean (exit 0). Pins: a_payloaded_none_case_refuses_at_the_user_line_only renamed back to the colliding head e (was the opt workaround), new a_private_head_name_never_overrides_another_files_arm_binder (generic head, asserts clean). ds-check 682 passed, ds-cli 921 passed, ds-lower head_arm e2e 4 passed; fmt + clippy -D warnings clean on both packages.