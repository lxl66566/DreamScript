---
id: m9-semver-10-policy
description: "Semver from 1.0 on has no operational policy: propose the breaking-change classes and land the 1.0 bump checklist"
status: open
priority: 1
type: task
tags: [M9, release]
created_at: 2026-12-14T22:07:34.410274673Z
updated_at: 2026-12-14T22:07:34.410274673Z
---
A3 rules rapid-break until 1.0, semver after; nothing operationalizes the switch. The workspace sits at 0.4.0 with four tagged releases, `release.yml` builds the eight triples behind the cross-triple dry-run gate, crates.io is ruled out (`crates-publish-policy`), and the language's distribution contract is the blake3-pinned bundle store. Missing: the policy that says what 1.0 freezes and what a post-1.0 breaking change looks like.

The slice: propose the policy for the author's ruling, then land the mechanical checklist.

Accept:
- The breaking-change policy proposal lands in the record: what counts as breaking across the language surface (a spelling, a refusal's code or meaning, a checking outcome on previously accepted source), the dsmod format majors, the @std face signatures, the bundle-store contract, and the deprecation path inside bundle distribution (how a breaking change announces and how long the old spelling rides).
- The 1.0 bump checklist lands: workspace version, the tagged-tree gate, the release dry run, the status row, and the tier-2/tier-3 tiering contracts' semver face (what a compiled-artifact consumer may rely on).
- The first post-policy change classifies by the policy as the worked example.
- The ruling itself stays the author's; this card delivers the proposal and the checklist.
