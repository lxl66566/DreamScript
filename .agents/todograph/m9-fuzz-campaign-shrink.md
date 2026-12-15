---
id: m9-fuzz-campaign-shrink
description: "Fuzz campaigns with shrinking regression seeds: budgeted per-class campaigns and the artifact-to-seed discipline"
status: open
priority: 1
type: task
deps: [stencil-extract-assert-polarity]
tags: [M9, fuzz]
created_at: 2026-12-14T22:07:34.434403601Z
updated_at: 2026-12-14T22:07:34.434403601Z
---
M9's fuzz sentence is "fuzz campaigns with shrinking regression seeds"; what exists today is the standing net, not the campaigns. Fifteen targets build (fuzz-target-health), the nextest mirrors run capped counts in CI (`fuzz.yml`'s FUZZ_RUNS matrix, workflow_dispatch only), and the parity target documents the artifact-to-triage path — but no long-form campaign has a record, and no card governs the shrink-and-land discipline (a crash artifact minimized with `-minimize_crash`/`-tmin`, the reproducer landing as a corpus seed plus a pinned nextest fixture, the finding card leaving `carded()` with its fix per the fuzz README's own contract). Two standing facts shape the slice: the pitfalls board mandates explicit `-dict=` per campaign and `-runs=` on Windows; and every cargo-fuzz build currently carries the empty stencil table (the ASan-instrumented stencil C breaks the relocation-free paste contract until `stencil-extract-assert-polarity` lands), so today's campaigns silently exercise tier 1 only.

The slice: run budgeted campaigns per target class on the quiet dev host (flock-exclusive wall-clock budget per class, mirrors left to CI), and stand up the shrinking discipline.

Accept:
- A campaign record per target class (the byte-noise pair, the generator pair, the framing trio, the reader pair, the parity differential) naming its wall budget, dictionary, corpus start, and outcome: zero crashes, or every crash triaged into a finding card with its minimized reproducer landed as a corpus seed and a nextest-pinned fixture in the same commit as the fix.
- The artifact-to-seed path (minimize, seed, pin, uncard) written into `fuzz/README.md` so the discipline survives the round.
- Campaign flags follow the polarity card's ruling (`--sanitizer none` or the degrade marker), recorded in the campaign body; a campaign run before that ruling is void for tier-2 reach.

Trigger: this card waits on `stencil-extract-assert-polarity` only for its build flags and tier-2 reach; the tier-1 byte-noise campaigns may run whenever a quiet window exists.
