---
id: probe-container-union-ctor-refusal
description: Union/optional type arguments refuse in constructor brackets (list[int?](), map[string, int?]()) while the same spellings check clean in type positions
status: done
priority: 2
type: task
tags: [check, diag]
assignee: lane-ctor
created_at: 2026-12-07T20:39:30.458752231Z
updated_at: 2026-12-07T21:04:40.000749767Z
done_at: 2026-12-07T21:04:40.000749767Z
---
Fresh-eyes probe lane-probe, 2026-12-08, prebuilt ds (main, pre-fix binary).

Union and optional type arguments are accepted in every type position but refuse in the constructor-application brackets, so an empty `t | none` container has no constructor spelling and the union-element containers the tutorial's value channel promises are unconstructible empty.

Repros (ds check):

- `const v: list[int?] = [1]` checks clean; `const v: list[int?] = []` checks clean; but `var v = list[int?]()` refuses DS2001 "the bracketed argument of `list[...]` is a type, not a value". `list[int | none]()` refuses the same way.
- `struct box2 { v: map[string, int?] }` (field type) checks clean; `var m = map[string, int?]()`, `map[string, int | none]()`, `map[string, (int | none)]()`, and `map[string, list[int?]]()` all refuse DS2001 "the bracketed arguments of `map[...]` are types, not values" with the caret on the union/optional spelling.
- A bare mixed literal `[1, none, 3]` refuses correctly (element unification); the annotated literal form works. So the gap is exactly the constructor brackets.

Expected: the bracket arguments parse as types in the constructor position the way annotations do, so `list[int?]()` and `map[string, int?]()` construct. The refusal message itself ("types, not values") shows the brackets are being read in expression mode only on this path.

Landed, lane-ctor, 2026-12-08, commit 89e8e80b `fix(ds-check): the constructor brackets read union and optional arguments as types`.

Ruling (machine-made, 2026-12-08): the constructor brackets read their arguments as a type parameter list in the constructor position — the same grammar annotations use, with no value reading; a bracket argument that is not a well-formed type keeps the existing not-a-type refusal (DS2001) at its own span. Implementation: the checker's `ctor_type_arg` reader (crates/ds-check/src/type_of/ctor.rs) gained the optional's try-postfix spelling (`int?` -> `Type::Optional`) and the union's left-folded bitor chain (`a | b` -> `Type::Union`) beside the path/paren/tuple/fn-type/nested-application spellings; the resolver's walk (crates/ds-check/src/resolve/file.rs) treats the same two spellings as type uses, so unknown members answer DS2004 exactly as in annotations. Generic fn and generic enum case applications share the reader and gain the same spellings with no change to their landed pins; the parse layer needed nothing (the bracket grammar already carries the spellings as expression-position nodes, and the pest grammar keeps its expression reading because ordinary indexing shares the bracket shape).

Before: `list[int?]()`, `list[int | none]()`, `map[string, int?]()`, `map[string, (int | none)]()`, `map[string, list[int?]]()` all refused DS2001 "types, not values" while the same spellings annotated clean. After: all construct clean; `list[1]()` keeps DS2001; `list[nope?]()` and `list[x | none]()` (x a value) answer DS2004 unknown type, one diagnostic, at the member's span. Runtime agrees with the annotated-literal path with no lowering change: `list[int?]()` constructs empty, `push`/`set` stage both spellings, and the for-iteration narrow reads elements back through `is none` — ds-lower e2e pin `constructor_spelled_union_elements_match_the_literal_path` in optional_word_union_e2e.rs, check pins in crates/ds-check/tests/union_ctor_args.rs (both green; full -p ds-check -p ds-lower -p ds-cli run green except the pre-existing DS2022 cascade).

Siblings carded: probe-union-elem-get-trap (indexed `get` on a union-element container traps at runtime — pre-existing on main for the annotated-literal spelling too, which is why the e2e pin reads back through for-iteration) and fix-lower-probes-tag-none-reserved (48 ds-lower pins fail on clean main HEAD with DS2022 `tag none`, pre-existing, verified with the lane's changes stashed). Also noted: the ds-meta `#[default]` mint mirror (derive/mint.rs `bracket_arg`) already rides the fn-type node for optionals and deliberately keeps its union refusal ("no clause lifts it"), so it needed no change for this ruling.
