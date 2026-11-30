---
id: fmt-payload-doc-drop
description: ds fmt drops the /// doc run above a one-line struct-payload enum case; the field slot claims the run and the inline print omits it
status: done
priority: 2
type: task
tags: [M7, S, correctness]
assignee: r2e
created_at: 2026-11-29T12:45:54.944856786Z
updated_at: 2026-11-29T12:45:56.551874388Z
---
Found 2026-11-29 in the bare-case doc lane (r2b): beside the bare-case bug it fixed, ds fmt drops a /// doc run placed above a ONE-LINE STRUCT-PAYLOAD enum case — the field slot claims the run (the payloaded-case doc slots render fine per the doc face), but the inline one-line payload print omits it, so the doc disappears from the output entirely. Multi-line payloaded cases keep their docs (verified in the landed trivia pins); only the one-line spelling drops.

Landed 2026-11-29 (lane r2e). Root cause: a one-line payload case shares its source line with its payload fields, so the parse layer's member-doc rule attaches the run above the case to every payload field's doc slot; the formatter's one-line payload print has no field-doc site, so `is_member_doc` filtered the run out of the tail migration while no print site ever rendered it. The bare/tuple recovery (`enum_case_docs`) now covers a one-line struct payload too (the print branch's own `one_line` predicate scopes the claim), so the run prints above its case at the case's indent; multi-line payloads keep the field-grain placement unchanged. Pins: a byte-exact trivia repro with the multi-line forms beside it and idempotence, a POSITIVE fixture (count 108 -> 109), and the shape in the generated sweep.

The toml_pkg fixture restoration landed with it: the toml enum's six payloaded cases carry one /// line each (the doc face renders them under `case.field` per its first-payload-field attachment), the head comment's per-case fold dropped. No doc golden moved: `ds doc`'s checked-in reference covers the toolchain's own sources only, and nothing pins the toml package's doc output. The fixture's `ds fmt --check` gate is green; making it so also dropped four pre-existing trailing match-arm commas elsewhere in toml.ds (the file was not fmt-canonical at its base — the card's gate required it, and the toml_driver harness recomputes the bundle identity from member content, so no e2e pin moved).

Residual: `cargo clippy` (local stable 1.98 and nightly alike) fails on landed code in `crates/ds-parse/src/rebase.rs` (match_same_arms, cast_possible_truncation) untouched by this lane — pre-existing at this branch's base, left for its owning lane; it blocks a clean workspace clippy run over ds-fmt.

Follow-up from the original card (the toml_pkg fixture restoration) is done with this landing.
