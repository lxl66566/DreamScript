---
id: cli-compile-options-struct
description: compile_text is 459 lines over 9 positional params (3 bools) behind allow'd excess lints; fold options into a struct and extract the serve-tier block
status: done
priority: 3
type: task
tags: [M7, refactor]
created_at: 2026-12-03T20:22:53.781122139Z
updated_at: 2026-12-03T20:22:53.781122139Z
---
Verified 2026-12-04 (lane tooling-review): crates/ds-cli/src/source.rs:698; every new pipeline option widens all callers. Fold the option params into the existing Inputs struct or a CompileOptions and extract the serve-tier block (~:795-870) as a function.

## Landed (2026-12-04, lane cliref)
`CompileOptions<'a>` (script, no_ambient, allow_serve, prefix_cache, dep_dsi, graph) rides beside `Inputs`, not inside it: `Inputs` is the compile's framing (name/display/identity/dep_content), and folding the pipeline knobs there would make every framing site know the cache tiers — the orthogonal pair keeps each meaning (checked: extending Inputs would also churn every test framing constructor for no read gain). `compile_text(&inputs, sources, &options, after)` is the three-item seam; `fn_params_excessive_bools` and `too_many_arguments` allows retired (`too_many_lines` stays — the pipeline is still over budget). The serve-tier block extracted as `analyze_via_serve` answering `ServedAnalyze` (analyzed, served rows, ambient_served, the two park cells); it takes the registration inputs and shape and re-derives the two one-liner facts it needs. `compile`/`compile_linked` signatures unchanged. The source.rs edit re-keyed DS_BUILD_ID; ambient.dsmod and std.dsmod regenerated in this commit.
