---
id: tier2-member-call-arity-trap
description: "Corpus tier-pair gate red at 3689b4dfa: a member call inside the compiled map[k,v]#update instance stages 2 words at a zero-arity callee; green at ea961be3f"
status: done
priority: 1
type: task
tags: [tier2, conformance, jit, regression]
created_at: 2026-12-14T22:35:55.054806367Z
updated_at: 2026-12-14T23:04:33.127750974Z
done_at: 2026-12-14T23:04:33.127750974Z
---
Found 2026-12-15 (lane r19triage, machine, during the m9-deferred-additive-triage conformance sweep). The corpus tier-pair leg is red again at main tip 3689b4dfa: `the_log_analysis_program_buckets_traffic_and_services` fails its `--tier2` twin while tier 1 answers the golden bytes. The gate was green at ea961be3f (r19gate re-audit, 2026-12-15), so the regression sits inside ea961be3f..3689b4dfa.

Repro (deterministic, x86-64 stencil-gated host): `ds run --tier2 conformance/real_log_analysis.ds` aborts mid-run with `trap: callee expects 0 argument(s), 2 staged`, backtrace innermost `real_log_analysis::map[k, v]#update@114bed6299aca40d at std/ambient.ds:571:31` (the `self.set(key, f(default))` arm of the ambient map's `update` member), then `by_minute` -> `print_minutes` -> `report`. Tier 1 on the same file is byte-green. The staged count of 2 against an expected 0 says a member call inside a compiled per-shape member instance resolves a wrong (zero-arity) callee row, not an honest refusal.

Suspect window (the wave that landed after the green re-audit, 04:39..06:08): 4ed8cb6f5 (ds-jit: register call-out sites take the boundary's staging checks), ce16e9ba4 (ds-lower: enter_assumption_site clause branch), d46034337 (ds-lower: site-span mint serves the boundary shape class), e9926b789 (ds-lower: member_one_body_defers reuses the per-instance-only predicate), 2661c51ed (ds-jit: fail-side payload types by the dispatch mark), 07ab11153 (lower: NEGF64), e64ab0df6 (ds-jit: stencil extraction polarity), 81f1f017a (ds-jit: boundary ERR exit types by the dispatch mark), dd68ca5ea (ds-comptime NaN), and ed5f2638c's regenerated `crates/ds-stdlib/src/ambient.dsmod`/`std.dsmod` (the instance body's own artifact bytes changed). The trap fires through an ambient member instance calling a sibling ambient member (`update` calling `set`) and through a fn-typed parameter word (`f`), which narrows the face to the compiled instance body's member-call staging.

docs/en/status.md's M8 row still carries "the corpus tier-2 gate runs green ... re-verified 2026-12-15" from the ea961be3f audit; this finding supersedes that claim at 3689b4dfa. Accept: the trap minimized to a small fixture, the window bisected to the guilty commit, the fix landed, and the full tier-pair gate re-run green on the gate host.

Closed 2026-12-15 (coordinator): the face is the CALLS trip shim decoding the staged callable word by its static Fn slot kind while the entry contract admits callable-defaulted closure Refs there; fixed by lane r19regfix (08f39ea12, the CALLS callee and Fn-kind args must be LoadFunc mints else Refused::SlotKind), the conformance item answers byte-identically under --tier2, and this card tracks the same finding as the r19-regfix-round landing.
