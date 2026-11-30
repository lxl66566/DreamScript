---
id: impl-trait-alias
description: "An impl spelling its trait through a type alias is a silent no-op: no obligations, no instance, clean check"
status: open
priority: 2
type: task
tags: [M2, S, correctness]
created_at: 2026-11-29T14:11:15.861996049Z
updated_at: 2026-11-29T14:11:15.861996049Z
---
Found 2026-11-29 by the static review round (lane r2q; reproducible on pristine main): an impl spelling its trait through a type ALIAS is a silent no-op — local and linked alike. Checks clean, runs no member obligations (a bogus member passes), declares no instance (the call site refuses DS2013). Site: crates/ds-check/src/type_of/item.rs:144-153 — the single-segment resolution hands `lookup_type` the alias's def, which carries no `trait_members` rows. Probed live on both spellings.

Same seam family as the consumer-impl obligations fix (d906f616): the fix shape follows that route — resolve an impl head through aliases to the underlying trait def before the obligations walk and instance declaration. Pin: an alias-spelled impl over a linked trait checks its obligations (bogus member refusing), declares its instance, and dispatches; the local twin beside it.