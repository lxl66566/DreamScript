---
id: single-case-application-values
description: A single-case generic enum application has no constructible value, so union_member_read's tagless arms are latent and unprobed
status: open
priority: 3
type: task
tags: [M3, correctness, review]
created_at: 2026-12-01T14:30:13.098714093Z
updated_at: 2026-12-01T22:56:14.544692834Z
---
Finding 3 of the 2026-12-01 round review (lane X), low. `union_member_read`'s tagless arms (crates/ds-lower/src/func/place.rs) handle "the application lays out as its sole case's shape", but no source produces one today: `only(4)` refuses as `a case construction` and bare `only` as `a case value's application`, both DS4009. The read path therefore stays latent and cannot be regressed-tested from source; status.md's M3 clause says the tagless layout is included.

Next slice: let a single-case generic enum application construct as its case's shape (ds-lower shape.rs/pattern dispatch), then re-probe the tagless member read and pin it; recorded in docs/en/pitfalls/language-surface.md so the arm is not deleted as dead code before then.
verified 2026-12-02 (lane-audit): premise stands — the tagless arms remain latent at crates/ds-lower/src/func/place.rs:158+ (the sole-case layout comment at :193); probed on 95ee1f25: only(4) refuses DS2002 and only[int](4) refuses DS2001, both unconstructible from source — the card's DS4009 citations drifted to DS2001/DS2002.