---
id: probe-dup-claim-ambient-fn-collision
description: "A user type-namespace claim over an ordinary ambient fn the ambient itself call-forms floods DS2014 at the ambient's sites (struct panic: 5)"
status: done
priority: 3
type: task
tags: [check, diag]
assignee: lane-fncol
created_at: 2026-12-07T21:11:30.275026922Z
updated_at: 2026-12-07T21:53:20.66074179Z
done_at: 2026-12-07T21:53:20.66074179Z
---
Sibling of probe-dup-claim-ambient-flood (landed 49d6e64c), measured by lane-dupclaim, 2026-12-08, post-fix binary.

A user struct/enum/alias/trait claiming the name of an ORDINARY ambient fn (not the reserved str conversion, which its own gate now refuses) registers cleanly — the name coexists across namespaces by design — but every call form the ambient's own text spells then refuses DS2014 (call-form ambiguous), primary spans inside ambient.ds, while the user's claim carries no diagnostic at all.

Measured repro: `struct panic { x: int }` -> 5 errors, all DS2014, all primary at ambient.ds panic(...) sites. Contrast: `struct println { x: int }` and `struct fields { x: int }` are clean today (the ambient declares those fns but never call-forms them inside ambient.ds), so a gate keyed on any ambient value name would over-refuse currently-clean programs.

Open question for the fixing lane: the refusal needs a predicate that distinguishes names the ambient's own text call-forms (panic, str) from names it merely declares (println, fields) without over-refusing the clean faces. Options seen: refuse at the claim when the ambient's own bodies contain a call-form use of the name (a collection-time read of the ambient AST's call shapes), or a per-name table grown from measured floods (the str gate's row is the precedent). Machine ruling deferred to the fixing lane; do not extend the landed STR_CONVERSION row with ordinary fn names without deciding the predicate.
Landed 9e5a5654 (lane-fncol, 2026-12-08), branch lane/r1-fncol. Machine ruling on the open predicate: option (a), the collection-time read of the compile's own trees' call shapes — not a per-name table. The str row reads a reserved recognition constant (`crate::STR_CONVERSION`), an identity the ambient wires by name; an ordinary fn's call forms have no such row, they live only in the text, and a measured-name table would go stale on every ambient edit while the charter prefers compile-time derivation. A ds-parse walk (`crates/ds-parse/src/callforms.rs`) collects the bare single-segment path callees each tree spells — the exact shape the resolver's call-form door reads; dot callees and bracketed heads resolve through other doors and ride nothing — exhaustive over the grammar with no wildcard arm, so AST growth is a compile error here, never a silently missed call form. The package grows the inventory per `add_file` ahead of the file's own claims and the serve path seeds the served trees the member compile never walks through `add_file`; beside `refuse_reserved_conversion`, a struct/enum/alias/trait whose name is both inventoried and value-carried refuses DS2005 at the head, so the claim declares nothing and every call form (the ambient's and the user's own) reads the value alone. Measured: `struct panic` 5 DS2014 primary-in-ambient -> exactly 1 DS2005 at the user's span, ambient riding only the first-defined evidence; `struct println`/`struct fields` clean; the claim beside its own call form stays 1 diagnostic; fresh two-file fixture pins the value-first face. No program that compiled clean changes face (the gate fires only where DS2014 would flood). Residual: the fresh multi-file face stays claim-time `lookup_value`-ordered like the landed gates (a claim collected before its value's file stays ungated, the flood then standing) — the ambient face is order-free because the served base always precedes; tag and fn heads need no gate (tag yields to the value, fn claims are same-namespace dups). 1982 tests green across ds-parse/ds-diag/ds-check/ds-cli; clippy -D warnings clean.
