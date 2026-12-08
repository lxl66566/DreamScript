---
id: comptimeaudit2-compile-total-budget
description: The step budget is per call site, so N runaway comptime bodies cost N times the refusal wall time and no total bounds the compile
status: done
priority: 3
type: decision
tags: [ds-comptime, ds-cli]
assignee: lane-ct-budget
created_at: 2026-12-04T09:58:58.419404841Z
updated_at: 2026-12-05T22:47:34.941739154Z
done_at: 2026-12-05T22:47:34.941739154Z
---
`evaluate` runs every comptime call site with its own `COMPTIME_FUEL`, and `evaluate_consts` every exported const initializer likewise (`crates/ds-comptime/src/lib.rs`). Each runaway body therefore refuses only after the full per-site budget: measured 18.9 s for one non-terminating loop on the dev host (the `a_non_terminating_comptime_loop_refuses_at_the_step_budget` test), so a source with N runaway sites stalls the compile about N times that long before the first refusal that would have stopped it.

- The compile has no total bound and the evaluator does not short-circuit: after a runaway site's refusal is recorded the loop drives the next site, so a package with 100 non-terminating bodies holds a `ds check` for roughly half an hour.
- The recorded contract makes the step budget the calling host's policy ("The budget is the calling host's policy, never a property of the code"), so a per-compile total is a ruling: either the host passes a total the evaluator draws down across sites with the total's own refusal text, or the evaluator caps the sites it drives and refuses the rest by name.
- The const side shares the shape (`evaluate_consts` drives every exported const).
- A pin cannot spend the production wall time: it needs a test-only budget knob (or a synthetic site count) so two runaway sites refuse in milliseconds.
