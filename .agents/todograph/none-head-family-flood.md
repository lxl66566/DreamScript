---
id: none-head-family-flood
description: Declaration heads spelling none (struct, enum head, alias, fn, trait) claim the reserved label and flood the ambient like the tag did
status: done
priority: 2
type: task
tags: [check, diag]
assignee: lane-none-head
created_at: 2026-12-07T20:37:04.553237315Z
updated_at: 2026-12-07T20:52:26.671020028Z
done_at: 2026-12-07T20:52:26.671020028Z
---
Found 2026-12-08 by lane/nonecase's sibling probe after the tag gate landed (e4086443).

Declaration heads spelling the reserved `none` label claim it in the type or value namespace and poison the ambient exactly like the tag faces did, measured with `ds check` under the std ambient:

- `struct none { x: int }` — 105 errors, all pointing into std/ambient.ds
- `enum none { a }` — 105
- `type none = int` — 107
- `fn none() -> int { 7 }` — 124
- `trait none { }` — 182 (one of them at the user's own line)

`const none = 1` stays clean (0 diagnostics): the value-namespace claim does not flip the sentinel.

The DS2022 gate (crates/ds-check/src/resolve/package.rs) covers payloaded enum cases and tags only. A head claim is the same seam one family up: every predeclared `none` sentinel and `t | none` union in the ambient flips on the claim. Direction: extend the reserved-label reading to declaration heads that mint a nominal def — the per-family transparency exceptions need their own ruling (an fn head is a value-namespace claim, unlike a tag's type-namespace one).

## Landed 2026-12-08 (lane-none-head, ab846b71, machine ruling)

Ruling (machine): every declaration head spelling the reserved `none` atom refuses at collection ahead of its namespace claim, minting DS2022 at the head's own span. Reasoning: the checker's sentinel readings guard on the namespace-agnostic "the package declares `none`" bit (`Package::declares` reads type, value, and case namespaces), so a head claim in either namespace flips every sentinel in the package and all the ambient's `t | none` unions stop solving — the same poisoning principle the tag gate recorded. No position gets the bare-enum-case transparency escape: a case restates its own enum's existing unit atom, a head never does. The gate is one shared helper (`refuse_reserved_none`, DS2022, message "`none` is the predeclared unit atom; <family> cannot claim the name") read by the struct, enum, tag, alias, trait, and fn/extern-fn arms of `collect_item`. The fn face needed its own seam: a bodied top-level `fn` converts at parse onto a const-of-lambda `LocalDecl` with a synthetic `Pattern::Binding`, bypassing the fn arm, so the Local arm gates a top-level binding named `none` — safe because a written binder never spells `none` (the atom pattern occupies the spelling and binds nothing), which is also why `const none = 1` measured clean all along. Extern fn shares the fn arm and gates with it. Counts under the std ambient, before → after: struct 105 → 1, enum 105 → 1, alias 107 → 1, fn 124 → 1, trait 182 → 1, extern fn 124 → 1, const 0 → 0. Sibling probes all clean, no new faces to card: inherent impl head `impl none` 0 (impls claim no namespace), trait member fn named `none` 0 (method tier only), `import @std as none` 0 (the link pass already reserves the selection). Pins: `a_declaration_head_named_none_refuses_at_its_declaration` (ds-check, six faces + use-beside isolation) and `a_none_declaration_head_refuses_at_the_user_line_only` (ds-cli, six faces under the ambient, zero ambient-file diagnostics). nextest ds-diag/ds-check/ds-cli 1642 passed, clippy -D warnings clean.
