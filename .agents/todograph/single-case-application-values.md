---
id: single-case-application-values
description: A single-case generic enum application constructs as its sole case's tagless shape, so union_member_read's tagless arms are live and pinned
status: done
priority: 3
type: task
tags: [M3, correctness, review]
created_at: 2026-12-01T14:30:13.098714093Z
updated_at: 2026-12-02T13:39:54.178877139Z
done_at: 2026-12-02T13:39:54.178877139Z
---
Finding 3 of the 2026-12-01 round review (lane X), low. `union_member_read`'s tagless arms (crates/ds-lower/src/func/place.rs) handle "the application lays out as its sole case's shape", but no source produces one today: `only(4)` refuses as `a case construction` and bare `only` as `a case value's application`, both DS4009. The read path therefore stays latent and cannot be regressed-tested from source; status.md's M3 clause says the tagless layout is included.

Next slice: let a single-case generic enum application construct as its case's shape (ds-lower shape.rs/pattern dispatch), then re-probe the tagless member read and pin it; recorded in docs/en/pitfalls/language-surface.md so the arm is not deleted as dead code before then.
verified 2026-12-02 (lane-audit): premise stands — the tagless arms remain latent at crates/ds-lower/src/func/place.rs:158+ (the sole-case layout comment at :193); probed on 95ee1f25: only(4) refuses DS2002 and only[int](4) refuses DS2001, both unconstructible from source — the card's DS4009 citations drifted to DS2001/DS2002.
Landed 2026-12-02 (lane C, branch lane/singlecase): the application constructs as its sole case's shape and the tagless arms are pinned from source. The shape walk agrees on the tagless span everywhere: `Shapes::sole_case_atom` names a one-case application's case atom, `payload_fields` and `atom_field_span` lay the application member out through `members_shape` (the case's own fields, no tag word) exactly as `atom_shape` already did, and `is_span_ty` returns false for a single-case application so `match` routes to the single-member path. Construction: `applied_case_value` takes the tagless `Shape::Struct`/`Tuple`/`Word` (a bare case's `union_member_value` emits its one tag word), `names_sole_member`/`bind_arm_pattern` accept the application's sole case as the scrutinee's member, and the wider union keeps its existing tagless arm in `union_member_read` (now live). Probed from source in crates/ds-lower/tests/generic_enum_values_e2e.rs: `a_single_case_application_lays_out_tagless` (construction, `var` re-store, member arm, struct field read, `is` narrow with a copy out of the wider union, and the wider union's tagless dispatch) and `a_bare_single_case_application_runs` (a sole bare case's one tag word). The deinit-carrying payload refusal is unchanged. The `only[int](4)` spelling is the indexed-callee (type-applied call) form, not a case construction, and keeps its checker DS2001: a case's application is resolved from the position's type, the existing generic-enum rule. Gates: nextest -p ds-lower 844/844 (1 skipped), -p ds-check 565/565; the clippy gate is blocked on this lane's base (a37a6ee8 predates main's 7c82747c clippy family, which also rewrote ctor.rs) and waits on the coordinator's rebase.
