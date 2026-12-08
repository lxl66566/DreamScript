---
id: round-narration-sweep
description: Refusal strings still narrate rounds in ds-comptime staging, ds-pkg resolve, and ds-check lambda; the diag-voice ruling extends there
status: done
priority: 3
type: task
tags: [diag, wording]
assignee: lane-voice2
created_at: 2026-12-05T22:48:59.923331979Z
updated_at: 2026-12-05T23:00:26.081793187Z
done_at: 2026-12-05T23:00:26.081793187Z
---
Landed (machine ruling 2026-12-06, lane/voice2): refusal details describe the behavior, no round narration. The recorded residuals reworded: the four ds-comptime staging refusals (the arity gate, the fence's admitted-helper sentence, the two type-argument gates — the non-path arm now answers 'refuses here' in the stage gate's own voice), the admission default-body refusal (the slice does not plan the default body's copy), ds-pkg's artifact conflict ('one version per name'), and the checker's comptime-parameter surface (no type parameters, every parameter comptime, the annotation sentence) beside the two resolve refusals (a function value has no callable word; an unbound case's enum). The repo-wide sweep extended the same ruling to the ds-lower face: the sixteen 'this round' lowering reasons and the five 'yet' hedges (defer's lowering, the extraction family's synthesis, list values' runtime shape, the handler claim hand-off pair) and the Unsupported header's 'does not cover it yet'. Codes, spans, and classes untouched; the substring pins kept matching (comptime_e2e's arity fragment, ds-pkg's 'one version per name', the two 'did not bind' pins, run.rs's default-body fragments), width_limits's full-header pin moved with the text, and trait_dispatch_e2e dropped its expect's round name. Deliberately kept: the 'M3 runtime contract' naming (the standing tier name the docs define, quoted in pitfalls) and the behavioral 'landed/lands' strings (positions, not narration). ds-comptime 69/69, ds-pkg resolve 5/5, ds-check resolve 18/18, ds-lower width_limits 6/6 and trait_dispatch_e2e 12/12, the four crates fmt-clean.