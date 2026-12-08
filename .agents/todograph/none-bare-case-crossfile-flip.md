---
id: none-bare-case-crossfile-flip
description: "A bare enum case none is transparent within its own file only: under the ambient it flips the ambient's sentinel uses (9 DS4017 into std/ambient.ds)"
status: in_progress
priority: 2
type: task
tags: [check, diag]
assignee: lane-nonevis
created_at: 2026-12-07T20:37:09.86264847Z
updated_at: 2026-12-07T20:54:07.528226327Z
---
Found 2026-12-08 by lane/nonecase's sibling probe after the tag gate landed (e4086443). Held out of that gate: the face predates it and the transparency ruling needs its own decision.

A bare unit case restating `none` maps onto the predeclared atom at the reserve mint and is pinned transparent in ds-check's `a_bare_none_case_stays_transparent` — but that pin is single-file. Under the std ambient, a user file spelling only `enum e2 { none }` leaves 9 DS4017 errors ("`none` is private to its defining file"), every primary span in std/ambient.ds, each naming the user's case def as the private definition. The ambient's own sentinel uses resolve to the user's private case def and refuse as private use.

Same-file the shadow resolves through the file's own entry, so the unit suite stays green; cross-file the first-declaration-wins case namespace hands the ambient's uses to the user's def. The transparency reading holds per file only.

Direction to settle: either a bare `none` case in a file that is not the atom's own declares a distinct def (then the declaration-time gate should refuse it cross-file too, or scope the def's visibility to its file), or the sentinel's resolution must prefer the predeclared atom over a foreign file's case-family def. Decide before touching the gate — the existing transparency pin is the contract to keep.
