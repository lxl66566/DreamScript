---
id: instance-key-tag-precision
description: Shape keys mint payload atoms a body never tag-dispatches on; zero-tag-word bodies of one member key apart — word-structure keying is the missing precision
status: open
priority: 3
type: task
tags: [M6, performance, lowering]
created_at: 2026-12-02T22:45:55.352237226Z
updated_at: 2026-12-03T22:28:25.52140337Z
---
Found by the item 171 measurement (2026-12-03, lane m171, filed on card 171's body): the corpus's only shareable bodies — 8 of 15 multi-shape instances, all `map[k,v]#keys` applications — are byte-identical after masking TAG_TEST/TAG_TEST_NOT/TAG_NEW operands, yet key apart because the shape key folds each application's minted payload atoms even where the body runs zero tag uops. The 171 ruling (staged tag words) does not address this class: the bodies need a key over word STRUCTURE (frame layout + the tag ids a body actually tests), not staged tags.

Next slice: decide whether the instance key can legitimately drop atoms a body never tag-dispatches on (a key-precision pass at plan time: the body's tag-operand set intersected with the shape's atoms), what that does to the template/consumer replay contract (the dsmod template rows and the consumer's re-instantiation both read today's keys), and whether the 224-byte-class corpus saving scales for library-scale code before committing; parked until a measured program makes the class real.

2026-12-04 (queue triage): premise re-verified at b03549ef — instance_key (crates/ds-lower/src/func/instance.rs:771) still folds every recorded type shape over the substitution, shape-keyed not word-structure keyed; the 42743b56 consolidation moved the walk behind the member and free-generic planners without changing the keying structure, so the park stands.
