---
id: fn-type-slot-dead-syntax
description: fn-type slots accept literal defaults and mode prefixes no consumer ever reads
status: open
priority: 2
type: task
tags: [ds-parse, surface]
created_at: 2026-12-12T20:32:54.48494293Z
updated_at: 2026-12-12T20:33:02.856656837Z
---
f0db69dc made fn-type slots take spelled signature types, keeping the binder-flavored vestiges legal: `fn(x: int = 3) -> bool` (a literal default) and `fn(mut string)` (a mode prefix) parse and check clean. No consumer reads them: the fn atom carries parameter types alone (solve.rs `fn_atom(&param_tys, ret_ty)`), an indirect call stages positionally with an arity refusal (defaults never enable omission — `g()` against `fn(x: int = 3) -> bool` refuses DS2007), and named arguments on fn-typed calls refuse outright. The vestige is dead syntax: accepted, never consulted, invisible in every diagnostic.

Directions: tighten `fn_param` to refuse `param_default` (and decide the mode prefix: refuse, or keep as inert documentation), or record the vestige as intentional in the grammar comment. The tighter grammar is one rule edit plus parse-suite rows; the checker needs no change either way. Empirically pinned today: positional slots, `name: type` slots, generic bare slots, and mixed spellings all lower; defaults and modes ride along inert.


Cross-link: the r15-rev2 lane reviewed the parse/check pair (f0db69dc + 8d20d64f) together; 8d20d64f's covers carry their regression test at f4b5ac0c (crates/ds-check/tests/type_of.rs never_typed_scrutinees_and_receivers_answer_their_covers); 588cda36 fixed the dot-call receiver's value-first reading the review surfaced. This card is the parse-side residue.