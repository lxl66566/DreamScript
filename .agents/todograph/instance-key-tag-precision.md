---
id: instance-key-tag-precision
description: Shape keys mint payload atoms a body never tag-dispatches on; zero-tag-word bodies of one member key apart — word-structure keying is the missing precision
status: open
priority: 3
type: task
tags: [M6, performance, lowering]
created_at: 2026-12-02T22:45:55.352237226Z
updated_at: 2026-12-04T12:01:31.248067501Z
---
Found by the item 171 measurement (2026-12-03, lane m171, filed on card 171's body): the corpus's only shareable bodies — 8 of 15 multi-shape instances, all `map[k,v]#keys` applications — are byte-identical after masking TAG_TEST/TAG_TEST_NOT/TAG_NEW operands, yet key apart because the shape key folds each application's minted payload atoms even where the body runs zero tag uops. The 171 ruling (staged tag words) does not address this class: the bodies need a key over word STRUCTURE (frame layout + the tag ids a body actually tests), not staged tags.

Next slice: decide whether the instance key can legitimately drop atoms a body never tag-dispatches on (a key-precision pass at plan time: the body's tag-operand set intersected with the shape's atoms), what that does to the template/consumer replay contract (the dsmod template rows and the consumer's re-instantiation both read today's keys), and whether the 224-byte-class corpus saving scales for library-scale code before committing; parked until a measured program makes the class real.

2026-12-04 (queue triage): premise re-verified at b03549ef — instance_key (crates/ds-lower/src/func/instance.rs:771) still folds every recorded type shape over the substitution, shape-keyed not word-structure keyed; the 42743b56 consolidation moved the walk behind the member and free-generic planners without changing the keying structure, so the park stands.

2026-12-04 (lane instanceaudit, per-shape instantiation audit): the four erasures re-verified in today's code — a struct field keys by its word span alone (nested member atoms dropped), a `Ref` word by its heap kind, a deinit atom by its own id, an application by its case atoms. The struct erasure stays unreachable for a wrong answer because the checker refuses every member test over a variable-typed scrutinee: `match w.u { int => .. }` with `u: t | none` answers DS2045 (`a bare int names no member of none | $t#2`), and a union-typed parameter naming a member refuses DS2001 (`argument has type held, not contained in t | none`). The key must carry the nested members before either refusal lifts.

Same audit, fixed: `handler_handled` reaches the `.err`/`.ok` dispatch through the lens like every other checked row, but the key's own and replay type lists (`body_types`) omitted it while the per-copy list already carried it; both arms now push the row. No reachable program exercises it today — the checker refuses a handler over a variable receiver (DS2001) — so the coverage is the belt, not a wrong-answer repair.

Same audit, pinned: a tuple element that is a generic application keys its own case atoms (two applications plan two bodies, each arm testing its own tag), and a deinit-carrying tuple answer keys unshared with each answered element's hook firing once at the frame exit (`crates/ds-lower/tests/shape_instantiation_e2e.rs`).

Residual (parked, unchanged): word-structure keying — payload atoms a body never tag-dispatches on still split same-structure bodies (card 171's measurement).
