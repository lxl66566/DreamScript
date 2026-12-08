---
id: probe-container-union-ctor-refusal
description: Union/optional type arguments refuse in constructor brackets (list[int?](), map[string, int?]()) while the same spellings check clean in type positions
status: in_progress
priority: 2
type: task
tags: [check, diag]
assignee: lane-ctor
created_at: 2026-12-07T20:39:30.458752231Z
updated_at: 2026-12-07T20:42:29.628171775Z
---
Fresh-eyes probe lane-probe, 2026-12-08, prebuilt ds (main, pre-fix binary).

Union and optional type arguments are accepted in every type position but refuse in the constructor-application brackets, so an empty `t | none` container has no constructor spelling and the union-element containers the tutorial's value channel promises are unconstructible empty.

Repros (ds check):

- `const v: list[int?] = [1]` checks clean; `const v: list[int?] = []` checks clean; but `var v = list[int?]()` refuses DS2001 "the bracketed argument of `list[...]` is a type, not a value". `list[int | none]()` refuses the same way.
- `struct box2 { v: map[string, int?] }` (field type) checks clean; `var m = map[string, int?]()`, `map[string, int | none]()`, `map[string, (int | none)]()`, and `map[string, list[int?]]()` all refuse DS2001 "the bracketed arguments of `map[...]` are types, not values" with the caret on the union/optional spelling.
- A bare mixed literal `[1, none, 3]` refuses correctly (element unification); the annotated literal form works. So the gap is exactly the constructor brackets.

Expected: the bracket arguments parse as types in the constructor position the way annotations do, so `list[int?]()` and `map[string, int?]()` construct. The refusal message itself ("types, not values") shows the brackets are being read in expression mode only on this path.
