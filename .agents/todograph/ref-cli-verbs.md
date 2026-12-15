---
id: ref-cli-verbs
description: "Ruled (machine, pending author review): CLI verbs stay outside reference.md — the dumper keeps the language and @std surface; doc homes: ds help, README"
status: done
priority: 2
type: task
tags: [M9, docs]
created_at: 2026-12-14T22:33:00.090763034Z
updated_at: 2026-12-14T23:05:11.02279303Z
done_at: 2026-12-14T23:05:11.02279303Z
---
## Charter ruling (r19cliref, 2026-12-15, machine-made pending author review)

CLI verbs stay outside reference.md's charter: `ds doc` keeps rendering the language and @std surface alone, no verbs section lands, and the reference regenerates unchanged. The three ruling criteria each answer against the extension route. Explainability budget: reference.md is the lookup face for language facts — its own header says "language and @std reference" — while verb spellings, flags, and exit-code semantics are operational tool docs, not language surface. Single authority: `ds --help` and `ds <verb> --help` are clap-generated from the same `Command` enum in crates/ds-cli/src/main.rs that is the verbs' single source, so the tool's self-documentation cannot drift from the definition by construction; a reference verbs section rendered from that enum would duplicate `ds --help`'s bytes into the reference, and anything richer (per-verb flag tables, exit-code semantics) has no definition-side metadata to render from — it would be a second handwritten verb list living inside the dumper, exactly what this card forbids. Maintenance: extension adds a third regen trigger (every verb or flag move forcing a reference.md regen commit) for zero capability gain over the tool's own help. The m9 census criterion "every CLI verb appears in reference.md" conflated the language surface with the toolchain surface; the gap the census measured is not a reference gap. The ruling lives on this card pending author review; graduation into the author's design record is the author's move.

## Doc-home facts (2026-12-15 survey)

`ds --help`/`ds <verb> --help`: mechanical, complete, 16 enum verbs with `build-id` deliberately `hide = true` (internal build-identity query). README "The `ds` CLI": hand-written table covering all 15 visible verbs plus the `--error-format` face, unpinned. tutorial.md: 11 of the 15 visible verbs taught in context; `ds doc`, `ds init`, `ds new`, `ds link` appear nowhere in it — acceptable, the four are package-lifecycle and doc-dump helpers a language tutorial need not walk.

## Residual (recorded, not built)

The README table is the only unpinned verb surface: a future verb landing without a README row would go uncaught (the tool help cannot drift; the README can). A README drift pin is a README-governance decision outside this lane's red lines, so it is recorded here only.

## Landing

Charter pin `the_reference_renders_the_language_sections_alone` in crates/ds-cli/tests/doc.rs asserts the bare dump's section set is exactly Language (ambient) and @std, and the dumper's module comment states the charter, so a future verbs section lands only by re-deciding the charter and re-pinning. reference.md bytes untouched (no dumper output change); the drift pins stay green.
