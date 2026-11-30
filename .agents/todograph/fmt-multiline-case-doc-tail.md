---
id: fmt-multiline-case-doc-tail
description: ds fmt drops a case-level /// run above a multi-line struct-payload enum case; no slot or recovery claims it, it rides the item's tail line
status: done
priority: 2
type: task
tags: [M7, S, correctness]
assignee: ""
created_at: 2026-11-29T15:40:00Z
updated_at: 2026-11-29T13:27:11.573274427Z
---
Found 2026-11-29 in the doc-bare-case-slot lane (r2k) while probing the doc face's new case recovery: `ds fmt` mangles a /// doc run placed above a MULTI-LINE struct-payload enum case. Over

```ds
pub enum shape {
  square
  /// The point case doc.
  point {
    /// The x axis.
    x: int,
    y: int,
  }
}
```

the case-level run rides the item's tail: `ds fmt` prints the enum, then `} /// The point case doc.` after the closing brace. Root cause: the payload fields' doc slots claim only the runs on their own line adjacency (the field doc prints fine), and `enum_case_docs` skips a multi-line struct payload entirely (the one-line fix claimed only the shape whose inline print has no field-doc site), so the case's run is skipped by neither `is_member_doc` nor the case recovery and falls through to the tail migration. The r2e pins covered multi-line payloads with field docs, never a case-level run above one. The doc face is unaffected — it recovers the run by line adjacency at the case, independent of payload shape. Fix shape: let `enum_case_docs` claim the run above a multi-line struct payload's case too (no field slot holds it, since the payload opens on the case's line) and `write_enum`'s case loop print it above the case at the case's indent.

Landed 2026-11-29 in lane r2m: the multi-line skip in `enum_case_docs` is gone, so every case shape claims the run above its own line by the same recovery (the one-line predicate no longer scopes the claim, since a multi-line payload's case-level run is held by no field slot either — a field's run sits directly above the field's line, below the case's). Gates: a byte-exact trivia repro with the case-level and field-level runs together and the one-line, tuple, and bare forms beside it, plus idempotence; a POSITIVE fixture (count 110); a doc-carrying multi-line payload case in the generated sweep. The r2e pin that asserted the pre-fix tail placement for this shape (`} /// not the case's`) flipped to the recovered placement.

Family audit to closure (r2m, 2026-11-29): probed every enum-case doc placement systematically — bare, tuple, one-line payload, multi-line payload, each with and without field docs, multi-line doc runs, `#[default]` cases, an enum's own doc beside case docs, a same-line tail comment, and a fully inline enum; every run prints in its place and every form is idempotent. The only runs that still ride the item's tail are the ones the parse rule itself refuses: a doc a blank line cut loose and a plain `//` comment (both stable and intended, the same rule the bare-case family pinned). The family is closed; no fourth shape found.
