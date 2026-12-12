---
id: check-probe-round-r2
description: the fresh-eyes ds-check probe round r2 (lane-checkprobe2)
status: done
priority: 2
type: task
tags: [audit, diag, ds-check]
assignee: lane-checkprobe2
created_at: 2026-12-09T20:07:02.625058294Z
updated_at: 2026-12-09T20:16:50.164930437Z
done_at: 2026-12-09T20:16:50.164930437Z
---
Current state: the 2026-12-10 fresh-eyes ds-check probe round r2 (lane-checkprobe2, worktree r1-checkprobe2 on lane/checkprobe2 @ main 5c4ed129, ds build 0815430f, probes committed under probes/lane-checkprobe2/, private DS_CACHE /tmp/checkprobe2-cache removed after the round). 41 probes over five families (affine edges, union discipline, generic/impl edges, checker/lower trust boundary, UFCS dispatch); five finding cards filed open (tags audit+ds-check); clean verdicts below so future lanes do not re-probe.

Findings (all created 2026-12-10):
- check-list-linear-get-ds4009 (p2): a ~Copyable list element read through the checked get checks clean and refuses DS4009 at run ("the checker accepted it").
- check-supertrait-default-body-ds2013 (p2): a sub-trait default body over a supertrait member refuses DS2013 on `$Self#202` at the trait declaration; the supertrait hop never licenses the obligation.
- check-ds2002-non-inference-sentences (p3): DS2002 minted for the place-root copyability gate (map place over a ~Copyable root) and the .err empty remainder.
- check-clean-lower-refuses-r2 (p3): six checker-clean constructs refuse DS4009 at run (suffixed literal, named fn-call args, tuple-union scrutinee, union-list ==, generic fn value binding, box-borrow var binding).
- check-union-interpolation-multiword (p3): the tutorial's union-receiver interpolation promise refuses every multi-word union with the keyed-chain staging sentence.

Clean ledger (do not re-probe these green):
- Affine edges: move-then-use over ~Copyable bindings, consume-mode calls, list push, closure captures (~Copyable and the tutorial's mutating var capture) all render the two-span DS3001 with honest notes; loop-carried moves refuse ("moved again on a re-executing path"); re-init after a move is legal; conditional (one-branch) and both-arm moves of owned values refuse after the join; plain copyable values copy legally; struct-field and tuple-element linearity inherits with the consumed note; a borrowed ~Copyable param escaping its window (returned, or moved into a consume call) refuses DS3005; box get/set/unbox hooks fire exactly once at run; a var rebind fires the replaced value's hook once; deinit on the early-return path fires once.
- Union discipline: unannotated handler parameters type at the handled members (field projection over a multi-class handler type refuses crisply); set-difference typing is exact (the .err answer carries no covered member); map_err remap (the parse_user pattern) types; exhaustiveness DS2003 names the missing set; optional match orders both green when label arms precede the binder — a binder arm legitimately takes the whole union (arithmetic over it refuses; an arm after a full-binding binder refuses DS2045 against never, the dead-arm face); is takes union right sides; refinement resets at assignment; t? is legal in every annotation position; payload binders bind positionally and guards slide; never arms stay out of the widened result; bare-label ambiguity needs the declarations in different files (per-file label namespace: same-file duplicate labels refuse DS2005 at declaration, cross-file pairs reach the use-site DS2046 with the qualified escape — consistent, not a finding).
- Generic/impl edges: a one-impl trait-typed parameter dispatches statically and runs; trait-owned default bodies and defaults stage at both call spellings; an impl may omit a default-bodied member entirely; the supertrait obligation gate on the impl side names super and head; foreign heads (int, and list[t] through a generic clause) impl and dispatch at run; named impls coexist with the unnamed row, the as/qualified selections reach them, and DS2050/DS2051 gates are crisp; overlap refuses DS2006 with both heads and a witness; DS2054 unmentioned return variable crisp; UFCS free-tier-first confirmed (a free fn wins over a same-named inherent member on the same receiver, 101 not 1 — the documented order), disjoint receivers coexist.
- Trust boundary: the pitfalls-documented empty-then else-store tail-read face has landed (checks and runs clean now); the generic-fn-value called shape refuses at the check's call gate with check/run parity; the tutorial's "refuses at lowering" inventory re-verified as still check-clean/lower-refused (the repro list lives in check-clean-lower-refuses-r2).

Not probed this round (left for later lanes): comptime and derive refusal surfaces, arena/chan linear payload gates, linked-package checker seams (the link lane owns those), DS4030 internal-face reachability from source.
