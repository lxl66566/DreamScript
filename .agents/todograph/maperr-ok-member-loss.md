---
id: maperr-ok-member-loss
description: map_err over a payloaded case loses the ok member - the ? split answers nothing-left on a legitimate extraction
status: open
priority: 1
type: task
tags: [review-2026-12-01, check]
created_at: 2026-11-30T22:07:30.412479757Z
updated_at: 2026-11-30T22:07:30.412479757Z
---
Found by lane r1-ambient (2026-12-01 round, C1 verification): `(t | parse_err).map_err(h)` with a payloaded-case answer loses the ok member - the `?` split in crates/ds-check/src/type_of/place.rs try_expr reports "`?` leaves nothing: every member of `bad_number` propagates [E4]", so the value side goes empty and the checker refuses a legitimate extraction. The tutorial's collections fence had to parse ints via `is parse_err` narrowing instead. Reproduce with a payloaded-case map_err feeding `?`; fix the split so the mapped error face replaces only the error members and the ok side survives.
