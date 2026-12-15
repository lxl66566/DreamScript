---
id: corpus-tier-pair-gate
description: "The corpus gate runs tier 1 only: a tier-pair leg byte-pinning each run golden under tier 2 on the stencil-gated host maps the tier-2 face set onto the corpus"
status: open
priority: 2
type: task
tags: [conformance, corpus, jit, tier2]
created_at: 2026-12-13T19:55:09.01346227Z
updated_at: 2026-12-13T19:55:09.01346227Z
---
# corpus-tier-pair-gate

## Current state

The corpus gate runs tier 1 only — crates/ds-cli/tests/conformance.rs references tier 2 zero times — so the whole tier-2 face set landed this window (the claiming string load c18dc23c, the word-1 span answers, the UndefSlotRead fix 1a9c82cb, the arena loop and frame-close boundary brackets 2826fa77, the answer crossing f532d9c2, the scratch pool fix 905a64bf, the entry seam and suspension door 32f5a868) answers only inside the ds-jit differential, ds-vm tier_switch/entry_flip suites and the ds-pins flip pin. The conformance goldens, the one place the real programs' answers are byte-pinned, never see a compiled page.

## Next slice

A tier-pair leg in the conformance gate: on the stencil-gated host (the word1 gate's own x86-64 Linux predicate), run each run-item golden a second time with tier 2 enabled and byte-pin the equality with tier 1's golden; hosts the gate refuses degrade to a skip, never a failure, mirroring the differential's own degradation legs.

## Accept

The corpus goldens answer identically under both tiers on the gate host; the skip path proven on a host the stencil gate refuses; the matrix's tier-2 rows (16-22 in docs/en/conformance-coverage.md) re-classified CORPUS in the same landing.
