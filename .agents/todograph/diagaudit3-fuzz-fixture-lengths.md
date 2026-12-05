---
id: diagaudit3-fuzz-fixture-lengths
description: The renderer fuzz mirror reads its fixture files' lengths from the registry, and its in-bounds spans reach the file's end
status: done
priority: 4
type: task
tags: [audit, diagnostics, render, fuzz]
created_at: 2026-12-05T23:59:00.000000000Z
updated_at: 2026-12-05T14:32:00.000000000Z
done_at: 2026-12-05T14:32:00.000000000Z
---
`crates/ds-diag/tests/render_fuzz.rs` declared the candidate files' lengths as `(0, Some(40))` and `(1, Some(46))` while `fixture_files` registers 39- and 38-byte sources, so the length the span generator read was not the file's. Nothing reds, because `Files::clamp_span` folds every overshoot into the file's bounds, so what drifted was the mirror's own claim: its doc listed "spans in bounds" and "stale offsets past the end" as the two exercised shapes, and for the second file both stale branches minted offsets past the end while the line-start branch capped at `len - 1` = 45 on a 38-byte file, so even the in-bounds arm mostly minted stale offsets.

Landed: `candidate_files` reads every registered file's id and length out of the registry the fixture just built and adds the first unregistered id for the degrade path, so the lengths track `fixture_files` and the empty third file stays honest. The honest lengths reopened one shape the drift had only covered by accident — a non-empty in-bounds span whose end is exactly the file's end (the clamp's identity boundary, and the shape whole-file spans carry), which `len - 1` cannot mint; the line-start arm now caps at `len` so it runs deliberately. A 2000-span probe over the fixed generator answered every claimed shape: in-bounds empty at the end, in-bounds non-empty on one line and across lines with and without the end, stale past the end, and the unregistered file. `cr_excerpt.rs` holds no restated length (every offset is `source.len()`-derived).
