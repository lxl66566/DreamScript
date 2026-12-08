---
id: comptimeaudit2-compile-total-budget
description: The step budget is per call site, so N runaway comptime bodies cost N times the refusal wall time and no total bounds the compile
status: done
priority: 3
type: decision
tags: [ds-comptime, ds-cli]
created_at: 2026-12-04T09:58:58.419404841Z
updated_at: 2026-12-05T22:47:29.286264964Z
done_at: 2026-12-05T22:47:29.286264964Z
---
**Current state**: landed on `lane/ct-budget` — a compile-wide step pool bounds both comptime drives.

**Ruling** (machine-made, the manager, 2026-12-06, recorded verbatim): a compile-wide total step ceiling sized at 64 times the per-site budget. When the pool exhausts, the whole compile refuses (not one more site) naming the site whose steps exhausted the pool — the same diagnostic voice the per-site refusal uses, with the total fact stated. Rationale: bounded worst-case compile for pathological sources, no false refusal for legitimate derives (64 sites is generous headroom over any realistic derive set), one counter threaded through the existing per-site budget machinery.

**Landed**: `COMPTIME_TOTAL_STEPS = 64 * COMPTIME_FUEL` in `crates/ds-comptime/src/lib.rs`, drawn down by a compile-scoped `Budgets` cell both drives charge beside the per-site wall (the new `evaluate_with_budgets` / `evaluate_consts_with_budgets` entries take the knobs; the production entries charge the ruling's sizes). A site's charge is its own wall capped at the pool's remainder, and the pool refunds each run's unconsumed steps (`Vm::last_fuel_left`), so sites answering well inside one wall never near the total. A pool-cut dry run or a zero charge refuses the whole evaluation at that site in the per-site refusal's voice with the total stated, and the drive short-circuits — no more sites run. The pool survives the const drive's per-level VM rebuilds. Pins (`crates/ds-comptime/tests/comptime_e2e.rs`): four runaway sites refuse at the pool naming the fourth — three site walls burn, the fourth never runs, all in milliseconds; a legitimate multi-site compile (two field walks + two build loops) passes under the production pool; a single runaway still answers the site wall first (its wall sits below the pool's, the production 64x ratio kept); two runaway initializers refuse the const drive at the pool.

The audit's original findings (2026-12-04), the pool answers each: `evaluate` runs every comptime call site with its own `COMPTIME_FUEL`, and `evaluate_consts` every exported const initializer likewise; one non-terminating loop cost ~19 s (debug host), so N runaway sites stalled the compile about N times that long, and the evaluator did not short-circuit between sites. The recorded contract stands unchanged: the step budget is the calling host's policy, never a property of the code — the pool is the host's own total, sized by ruling. The const side shares the shape and now shares the pool shape too. The pin knob lesson is realized as the explicit-budget entries, so no pin spends the production wall.
