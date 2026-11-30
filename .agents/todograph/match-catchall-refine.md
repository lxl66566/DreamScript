---
id: match-catchall-refine
description: "Corpus-found: a multi-case enum arm head does not refine the catchall binder (DS2014), and a literal bool match refuses DS2003 naming bool"
status: in_progress
priority: 2
type: task
tags: [M2, M, correctness, corpus-found]
assignee: r2x
created_at: 2026-11-29T14:10:06.999604214Z
updated_at: 2026-11-29T14:18:32.144808716Z
---
Found 2026-11-29 by the real-program corpus (lane r2p; both reproduce on pristine main; repros in conformance/records-real-programs.md):

(1) A match arm naming a MULTI-CASE enum's head does not refine the catchall binder: `match r { io_err => 0, xs => xs.len() }` over `list[string] | io_err` answers DS2014 (true ambiguity) — the binder keeps the whole scrutinee union, while the single-member `none` head over `t | none` refines fine everywhere. With a diverging sibling arm the `for ... in xs` over the binder answers DS2002 naming never outright. The dir-sync program carried five if-is re-spellings to dodge it.

(2) A match over `bool` with literal arms refuses DS2003 naming bool itself as the missing member: `match ok { true => "yes", false => "no" }` → `match on \`bool\` is not exhaustive: missing: \`bool\``. The if-else spelling works; the native_binding program dodged with it.

Both sit in the checker's match machinery (the arm-head unification and the exhaustiveness walk over scalar literals). Probe which seam each rides (the multi-case head's member subtraction against the binder's solved set; the literal-atom arm coverage over the bool atom), fix the refine and the coverage, and pin: (1)'s catchall binder narrowed with per-case arms and diverging-arm shapes both checking clean, (2)'s literal bool match exhaustive, and the landed refusal pins (an actually-non-exhaustive bool match, an ambiguous catchall) staying refused — the refusal classes must narrow, not vanish. Corpus programs may then shed their re-spellings in a follow-up sweep (do not edit the landed corpus files in this round — the workaround lines are the recorded evidence; a later sweep card owns the cleanup once this lands).