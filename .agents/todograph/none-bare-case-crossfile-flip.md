---
id: none-bare-case-crossfile-flip
description: "A bare enum case none is transparent within its own file only: under the ambient it flips the ambient's sentinel uses (9 DS4017 into std/ambient.ds)"
status: done
priority: 2
type: task
tags: [check, diag]
assignee: lane-nonevis
created_at: 2026-12-07T20:37:09.86264847Z
updated_at: 2026-12-07T21:10:35.743541656Z
done_at: 2026-12-07T21:10:35.743541656Z
---
Found 2026-12-08 by lane/nonecase's sibling probe after the tag gate landed (e4086443). Held out of that gate: the face predates it and the transparency ruling needs its own decision.

A bare unit case restating `none` maps onto the predeclared atom at the reserve mint and is pinned transparent in ds-check's `a_bare_none_case_stays_transparent` — but that pin is single-file. Under the std ambient, a user file spelling only `enum e2 { none }` leaves 9 DS4017 errors ("`none` is private to its defining file"), every primary span in std/ambient.ds, each naming the user's case def as the private definition. The ambient's own sentinel uses resolve to the user's private case def and refuse as private use.

Same-file the shadow resolves through the file's own entry, so the unit suite stays green; cross-file the first-declaration-wins case namespace hands the ambient's uses to the user's def. The transparency reading holds per file only.

Direction to settle: either a bare `none` case in a file that is not the atom's own declares a distinct def (then the declaration-time gate should refuse it cross-file too, or scope the def's visibility to its file), or the sentinel's resolution must prefer the predeclared atom over a foreign file's case-family def. Decide before touching the gate — the existing transparency pin is the contract to keep.
Closed machine-made by lane-nonevis in a2d9461e (2026-12-08, one seam with none-spelling-cross-file-shadow), settling the direction question: the sentinel's resolution prefers the predeclared atom over a foreign file's case-family def, via the file-serving predicate. The bare `none` case stays legal per file (the transparency pin is the kept contract) and maps onto the predeclared atom at the mint, so its def's atom IS the universe atom — the only corruption was the reading: every sentinel guarded on the package-wide "declares `none`" bit and the resolver's value/call reads handed foreign files' `none` spellings the private def, refusing DS4017 at the ambient's own spans. Ruling: `Package::declares_serving(file, name)` — a claim serves its defining file alone; a foreign file's `none` keeps the universe atom reading, no use recorded, no refusal; the claimant file keeps its own def resolution. Converted at the resolution seam (one predicate, thirteen sites across resolve, type_of, conv, import word, scope, and the lowerer's binding_atom, which carries the body's file so lowering agrees with the check). Before: 7 DS4017 rows into std/ambient.ds on the 07fa4f36 build (the card measured 9 pre-gate; the head gate's landing absorbed two rows). After: the exact repro `enum e2 { none }` checks exit 0 with zero diagnostics anywhere; a public claim keeps today's clean behavior; two coexisting claims stay clean. Pins: `a_bare_none_case_keeps_the_ambient_clean` (ds-cli) and `a_bare_none_case_claims_its_own_file_alone` (ds-check); `a_bare_none_case_stays_transparent` and the gate pins stay green. Residual recorded: none — the privacy-facing half of the seam rides the same predicate.
