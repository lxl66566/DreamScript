---
id: replay-refusal-span
description: "The replay refusals DS4025/DS4026/DS4027 render with no span: a bare header line, no location, no excerpt, so the call site goes unnamed"
status: done
priority: 3
type: task
tags: [M7, S, diagnostics]
created_at: 2026-12-03T06:45:00.000000000Z
updated_at: 2026-12-03T07:02:58.000000000Z
done_at: 2026-12-03T07:02:58.000000000Z
---
`LowerError::code()` carries the replay seam's three typed codes, and both renderers (`crates/ds-cli/src/source.rs:1248` and `crates/ds-cli/src/repl.rs:880`) build `Diagnostic::error(code, error.to_string())` with no label when `span()` answers none: the user sees `error[DS4025]: the linked generic `loud`'s body names a producer declaration ...` and nothing about which import or call site pulled that body in. The producer-side body names the generic, so the refusal is attributable to a declaration but not to a consumer program point. The link seam already blames refusals on the seeding call site (`LowerError::blamed_on`); the replay door needs the same treatment — thread the consumer span (the import row or the call that instantiates the body) into the replay refusal and attach it as the primary label. Pinned green today by `the_replay_refusal_classes_type_their_seams` (`crates/ds-cli/tests/package.rs`), which asserts only that stderr carries the code.

Landed 2026-12-03: the seed records the consumer point. `Package::linked_templates` carries the import declaration's span beside each template row, the three refusals mint with it, `LowerError::span()` answers it, and both renderers build one `source::lower_diagnostic` (the registered code plus a `the import replaying this body` primary label) — the message keeps the producer-side generic's name. No class lacked a consumer point: the seed decodes every linked template eagerly, before any call site exists, so the import row is the only program point the consumer wrote. `the_replay_refusal_classes_type_their_seams` now pins the `app.ds:1:1` location and the label for each class; the manual probe over the three fixtures renders the same location line over the member import. The lane's compiler edits re-key the checked-in `ambient.dsmod`/`std.dsmod` headers with byte-identical payloads, so the reseat belongs to the merged tree.
