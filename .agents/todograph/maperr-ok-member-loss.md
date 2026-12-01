---
id: maperr-ok-member-loss
description: map_err over a payloaded case loses the ok member - the ? split answers nothing-left on a legitimate extraction
status: done
priority: 1
type: task
tags: [review-2026-12-01, check]
assignee: lane-k
created_at: 2026-11-30T22:07:30.412479757Z
updated_at: 2026-11-30T22:47:09.898544403Z
done_at: 2026-11-30T22:47:09.898544403Z
---
Found by lane r1-ambient (2026-12-01 round, C1 verification): `(t | parse_err).map_err(h)` with a payloaded-case answer loses the ok member - the `?` split in crates/ds-check/src/type_of/place.rs try_expr reports "`?` leaves nothing: every member of `bad_number` propagates [E4]", so the value side goes empty and the checker refuses a legitimate extraction. The tutorial's collections fence had to parse ints via `is parse_err` narrowing instead. Reproduce with a payloaded-case map_err feeding `?`; fix the split so the mapped error face replaces only the error members and the ok side survives.
Fixed on lane/r2-maperr commit 6f8e3b71. The wrong refusal was reported by try_expr but minted upstream: the unannotated map_err split in extraction_call (crates/ds-check/src/type_of/call/select.rs) used the .err/.ok kept rule (inter of answer and receiver), which for a fresh mapped face declares the whole receiver handled, so the answer was the handler result alone and the ok member never survived - place.rs try_expr then correctly reported nothing-left on the crippled type. The split now maps the receiver's failure-taxonomy face (io_err/net_err/parse_err/utf8_err, case members included, resolved through defs_of_atoms + the case table, shadowing allowed), the body re-walks with its parameter at that face (mirroring the .err/.ok two-pass), and a receiver with no taxonomy member refuses as the disjoint handler. try_expr needed no change. Pins in crates/ds-check/tests/extraction.rs (map_err_keeps_the_ok_side_on_the_unannotated_handler) cover the card composition, identity lambda, param-use re-walk, enum-case face, the never-rendered disjoint refusal, and the ds2008 unit-return swallow staying shut through a map_err chain. Pre-existing on the lane baseline, untouched: 7 ds-check failures (conformance types_hybrid corpus count, effects rows) and 3 ds-cli failures (package artifact verify / linked reexport).