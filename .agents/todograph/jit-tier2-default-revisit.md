---
id: jit-tier2-default-revisit
description: "Re-decide tier-2's default: the CLI flag ships default off; default on re-decides when the wallclock tables carry tier-2 columns"
status: done
priority: 3
type: task
deps: [jit-tier2-cli-exposure]
tags: [perf, jit, tier2, cli]
created_at: 2026-12-08T22:17:46.785694487Z
updated_at: 2026-12-12T20:23:08.184761394Z
done_at: 2026-12-12T20:23:08.184761394Z
---
## Context (2026-12-09, machine-made, lane-clit2)

`--tier2` ships default off (jit-tier2-cli-exposure's ruling). The default-on face has three measured anchors: the merged-module install costs 0.65-0.85 ms per module at kernel scale (the granularity lane's own number) against a 13.8 ms trivial cold run (under 6%, but paid on every script-mode invocation and on the REPL's per-install face); off the verified stencil target (x86-64 Linux alone, ds-jit's build gate) the writer ships the empty table, so default-on buys every other host a per-module lowering pass with zero benefit; and every committed wallclock row is tier-1-keyed, so a silent default flip would re-key them. The realized win where the door opens is real: 5.4-11.2x on the scalar/call kernels, the seven face-bound kernels still within noise.

## Trigger

The wallclock and startup tables carrying tier-2 columns (the real-body faces card's sweep landing its rows) is the trigger the default decision waits on: default-on re-decides there, weighted by the install cost against the cold-start floor (0.9 ms --version face, 13.8 ms trivial run) and the off-target lowering dead weight. A platform-scoped default (on only where stencils verify) is the shape to judge against the bridge doctrine if the trigger fires — keying a flag's meaning to the host is what the command line must not do, but a DEFAULT keyed to the build's own verified target is the same class `platform_default()` already answers.

## Ruling (2026-12-13, machine-made, lane r15-tables): the CLI default stays off

The default stays off on today's evidence: the dev-host sweep (the per-kernel tier A/B table in `docs/en/pitfalls/testing-and-perf.md`, 2026-12-13) shows the two scalar-loop mains flipping 40-48x under tier 2 (float-loop 7309/153 ms, loops-arith 10109/251) while the closures kernel regresses 2.6x (8990/23672 ms, the per-call interpreted-main-to-page seam) and nursery 1.3x, with the callable-rows and callable answer-kinds faces still open (`word1-calls`; the per-main chain on `jit-tier2-real-body-faces`). Default-on today pays the per-module install cost on every invocation and hands hot closure paths a measured regression for a win two kernel shapes see. The exact trigger to revisit: the closures regression clears — the callable-rows and answer-kinds faces land and a sweep under the same protocol shows closures at tier parity — at which point the default re-decides against the Context section's install-cost, cold-start-floor, and off-target dead-weight anchors, a platform-scoped default judged against the bridge doctrine if the trigger fires. The ruling settles this card's question; the trigger itself lives on the face cards.
