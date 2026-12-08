---
id: probe-dup-claim-ambient-fn-collision
description: "A user type-namespace claim over an ordinary ambient fn the ambient itself call-forms floods DS2014 at the ambient's sites (struct panic: 5)"
status: in_progress
priority: 3
type: task
tags: [check, diag]
assignee: lane-fncol
created_at: 2026-12-07T21:11:30.275026922Z
updated_at: 2026-12-07T21:34:43.456102131Z
---
Sibling of probe-dup-claim-ambient-flood (landed 49d6e64c), measured by lane-dupclaim, 2026-12-08, post-fix binary.

A user struct/enum/alias/trait claiming the name of an ORDINARY ambient fn (not the reserved str conversion, which its own gate now refuses) registers cleanly — the name coexists across namespaces by design — but every call form the ambient's own text spells then refuses DS2014 (call-form ambiguous), primary spans inside ambient.ds, while the user's claim carries no diagnostic at all.

Measured repro: `struct panic { x: int }` -> 5 errors, all DS2014, all primary at ambient.ds panic(...) sites. Contrast: `struct println { x: int }` and `struct fields { x: int }` are clean today (the ambient declares those fns but never call-forms them inside ambient.ds), so a gate keyed on any ambient value name would over-refuse currently-clean programs.

Open question for the fixing lane: the refusal needs a predicate that distinguishes names the ambient's own text call-forms (panic, str) from names it merely declares (println, fields) without over-refusing the clean faces. Options seen: refuse at the claim when the ambient's own bodies contain a call-form use of the name (a collection-time read of the ambient AST's call shapes), or a per-name table grown from measured floods (the str gate's row is the precedent). Machine ruling deferred to the fixing lane; do not extend the landed STR_CONVERSION row with ordinary fn names without deciding the predicate.