---
id: r19-audit3-round
description: "Fresh audit round r19 (front/mid-end): parse, check, mod, lower"
status: done
priority: 2
type: task
tags: [audit, checker]
assignee: r19audit3
created_at: 2026-12-14T20:40:56.947288718Z
updated_at: 2026-12-14T21:04:02.527290328Z
done_at: 2026-12-14T21:04:02.527290328Z
---
## Round r19 audit: compiler front/mid-end (ds-parse, ds-check, ds-mod, ds-lower)

Human/机器: machine (lane r19audit3), 2026-12-14.

### Fixed in lane (commits on lane/r19-audit3)
- 01b6122e fix(ds-lower): the `(None, Some(solved))` clause arm in `enter_assumption_site` (crates/ds-lower/src/func/member.rs) was dead — the function unwraps `ctx.subst` at its top; the match now reads the unwrapped binding so the invariant is structural. ds-lower suite 1096 green.
- f4afeb61 refactor(ds-lower): `member_one_body_defers` re-walked `comptime_loops` where `member_body_is_per_instance_only` already answers the same containment test over `body.span`; deduped. ds-lower suite 1096 green.

### Observations (P2, no action taken)
- crates/ds-check/src/instance_solve.rs module doc says the declared set's condition cycles were "already rejected structurally at declaration, so the cap is a safety net". A cross-trait cycle over blanket variable heads (`impl[t: b] a for t` + `impl[t: a] b for t`) is invisible to the declaration-time CondEdges probe (distinct variables intern as disjoint atoms, so no containment edge exists) and only terminates through the solve-time MAX_DEPTH cap. Verified by CLI probe: the call refuses DS2013 at compile time with the correct verdict (the cycle has no base case, so "unsatisfied" is true), no hang, no declaration-time DS2009. No unsoundness; either soften the sentence or extend the probe.
- fuzz/README: the parity sweep excludes package members by design, so multi-file import-graph faces rest on the package probes only (crates/ds-check/src/import/tests.rs). Recorded as the accepted boundary.
- crates/ds-mod/src/read.rs byte-offset diagnostics ride zero-width spans (`Span::new(file, at, at)`), the same convention the lexscan's hole-break diagnostic uses; noted only.

### Verified clean
- ds-parse: lexscan byte-class dispatch, raw-string hash counting, block-comment and separator edges; arrowbudget keyword suppression against the grammar; rebase covers every Expr/Pattern/Type/StrPart/StmtKind variant (scripted diff against ast.rs); worker degrade paths. Suite 1194 green.
- ds-check: cancel_placement (bodied top-level fns fold to lambda locals, so the callee-follow works); instance_solve per-member vs shared substitution contracts documented and consistent; effects worklist fixpoint; typed error taxonomy maps every variant to a user code. Adversarial CLI probes: DS2003, DS2008, DS2009 (direct cycle), DS2012, DS2050, DS2051 all fire with precise spans and messages.
- ds-mod read.rs: canonical ULEB, capacity clamps ahead of rejection loops, framing/tiling/canonical order, never-panics contract holds on inspection.
- Error-code surface: docs/en/errors.md is generated and drift-gated (crates/ds-cli/tests/doc.rs); every code referenced in front-end comments is registered; the codes with no test pin (DS2024, DS3003, DS4015, DS4016) are registry-documented reserved (no minting site).
- Fuzz grid: parse, check, check_gen, parity, run_diff, read_dsmod, lower all present; parity `carded()` is empty (no known check-admits-build-refuses gap).
- Cross-crate layering: parse→ds-diag only; ds-mod→abi+diag; ds-check→abi,diag,mod,parse; ds-lower→abi,check,diag,dsi,mod,parse,fmt,meta,stdlib,vm. No back edges, no parse→check or check→lower leakage.
- check↔lower contract at the member-dispatch seam: discovery substitutes the clause through ctx.subst, the walk substitutes through `shapes.subst` (crates/ds-lower/src/func/facts.rs `member_call_clause`) — both produce the same concrete key.
