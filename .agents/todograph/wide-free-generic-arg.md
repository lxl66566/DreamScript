---
id: wide-free-generic-arg
description: "A generic call's argument stages one word: the free-fn argument face of the one-word staging seam outside the show dispatch"
status: done
priority: 3
type: task
tags: [check, lower]
assignee: lane-wide
created_at: 2026-12-08T03:55:09.879087541Z
updated_at: 2026-12-08T20:45:09.130463318Z
done_at: 2026-12-08T20:45:09.130463318Z
---
Landed 2026-12-09, lane/free-wide-arg, commit 1d4b84e6 (machine-made): the free-generic-argument face closes. The checker's demand scan gains its free-call seat (`wide_free_call_gate` in the same dispatch module, wired at the clause solver's `ClauseSite::Free` arm after the substitution settles): for each declared bound the written body genuinely dispatches over, a substitution the width face answers certainly wide refuses DS2001 at the call's own span ("the `f` call enters one generic body that stages the bound element as a single word; `t` spans more than one word"), and the refused site records neither instantiation nor bound answers, so the lowerer's free-evidence door ("a call into a free generic fn's body", the chain guard's one-word boundary) is unreachable. The demand receiver read tightened for both gates: a constructor application's receiver (`box[t]`, `list[t]`) stages its own Ref word, never the variable's value word, so it demands nothing — the box2-parameter wrapper family keeps checking clean and running (verified against the base binary: its honest refusal is the comptime-loop projection door at the member's own declaration, a different seat this gate must not preempt).

Refused at the check now (all DS4009 check-clean before, verified on a scratch worktree at the base commit): the direct struct seat (`shout(w)`), the tuple seat with a tuple-serving impl (`shout((1, "a"))`), the union seat (`shout(int | none)`, tag word beside the payload), and the peeled seat (`first_of(list[w])`, the substitution wide while the argument stays one Ref word). Served (pinned running): the wrapper body over a wide struct and the boundless fn over a wide tuple (per-shape instances, `free_generic_e2e` + the dual-verb conformance parity), the scalar argument under a live demand, the `str()` face (builtin-routed, untouched). The width face's None tiers (a body's own variable flowing in from a nested generic caller, reserved atoms, unsolved signatures, cyclic fields) keep the lowerer's voice.

Residuals: (1) the demand scan reads the caller's file's name resolutions, so a callee body in another file keeps the lowerer's voice (under-gate, never a false refusal); a caller textually before the callee reads no records the same way. (2) The bindingless face (`echo[t](x: t)` with a wide arg, no bound to demand) stays check-clean and traps DS4009 at the var-parameter staging — the lower-only voice this card's ruling assigns it; its honest check seat needs a width keyed by the parameter spelling, not the bound. (3) The moved lower pin's comptime-loop wrapper door (`member_run_door`) keeps its run-time voice — the gate correctly does not speak for it.