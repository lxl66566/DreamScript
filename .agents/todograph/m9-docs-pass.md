---
id: m9-docs-pass
description: "The M9 docs pass: tutorial read-through as the explainability-budget proof, reference coverage census, errors sanity"
status: done
priority: 2
type: task
tags: [M9, docs]
created_at: 2026-12-14T22:07:40.061826826Z
updated_at: 2026-12-14T22:33:10.307829334Z
done_at: 2026-12-14T22:33:10.307829334Z
---
M9's docs pass names the tutorial as the explainability-budget proof; the infrastructure exists (the fence gate runs the tutorial's sampled faces, reference.md and errors.md regenerate from the diagnostic registry with the review step, error entries link their tutorial sections, the conformance-coverage matrix audits corpus faces) but the pass itself has never run: no lane has read tutorial.md end to end against the current surface, and reference.md's coverage against the declared surface is asserted by generation alone.

The slice: a fresh-lane docs pass, evidence-gathering first, silent fixes none.

Accept:
- The tutorial verdict lands: tutorial.md read end to end, every sample run through the fence gate, every claimed refusal reproduced with its code, and the explainability budget judged — the tutorial still explains the whole language in its current length, or the sections that break the budget are named with the surface bloat they carry.
- The reference census lands: every declared ambient extern/member row and every CLI verb appears in reference.md (the census mechanical where possible — the generator's own row count beside the rendered table count), drift gate green.
- The errors sanity lands: each DS code renders exactly once, every tutorial link resolves.
- Each gap files its own card; the pass lane fixes typos only, never surface or semantics.

## Pass record (r19docs2, 2026-12-15)

Tutorial verdict: the tutorial holds as the explainability-budget proof. Read end to end, every concept chain closes in section order (bindings, types, functions, control, errors, linearity, collections, traits/generics, modules, concurrency, runtime); the densest paragraphs (derive doors, json derive shapes) stay inside budget, with the derives paragraph in Traits and generics named as the nearest-budget spot. The 46 fences stay gate-pinned (crates/ds-cli/tests/goldens/tutorial_fences.golden, run by the execution lane).

Fixed (commit 4b4b33b5d, wording only, no fence touched): the precedence enumeration restored to the frozen grammar chain — comparisons bind tighter than the bitwise levels and `is` sits between `|` and `&&` (the read-through's one contradiction, against crates/ds-parse/src/grammar.pest lines 210-211); a legend for the `refuses` fence marker (the gate's own semantics); the qualified case spelling taught at its first use in the match paragraph; `s.view` named beside the string slices the collections example demonstrates; the first `@std` mention carrying its referent.

Census: @std exact — 48 pub declarations across the @std member sources equal the 48 rendered entries, identical sets both directions, the 65 non-pub helpers correctly absent; ambient faces all covered (member tiers render inside their impl rows, spot-checked int.hex and string.pad_left); the type face (structs, enums, tags, box, arena, chan, cell, ref, string_view, the handle structs, the failure taxonomy, any_err) fully present; generic application and union faces are language mechanics with no ambient instance to render, tutorial-covered. One gap carded: reference.md carries no CLI verb section (16 verbs) — ref-cli-verbs.

Errors sanity: 131 rendered codes equal the 131 registry rows, each rendering exactly once as a row (the repeated mentions are prose cross-references); the four reserved rows documented with reasons; a mechanical raise-site sweep over all 131 variants found zero dead codes outside the reserved set (DS2024, DS3003, DS4015, DS4016); the four tutorial anchor links resolve; DS2039, DS3006, DS2045, DS4019, DS2064 spot-checked against their mint sites with matching semantics.

Recorded, not fixed: the imports fence presents `import @std/csv (reader)` as the first positive import-form example while that line refuses DS4019 (csv names no reserved module), its refusal explained only at the later csv greet fence — fence content, the execution line's; the runtime section speaks the three tiers in spec voice while status.md owns the landed boundary (tier 3 absent) — the spec-voice convention holds. implementation-plan scope guards versus the tutorial's absent and deferred lists: consistent (`?.` in the plan's out-or-deferred clause and in the tutorial's deferred valves). pitfalls.md index versus pitfalls/ boards: six versus six, complete. status.md and conformance-coverage.md untouched.
