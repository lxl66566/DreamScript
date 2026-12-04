---
id: pkg-unsatisfied-bound-gap-wording
description: UnsatisfiableBound rendered 'above every offered version' for a demanded version that sits below the highest offering
status: done
priority: 3
type: task
tags: [M7, pkg, resolve]
created_at: 2026-12-04T08:29:30.002985275Z
updated_at: 2026-12-04T08:29:31.460813931Z
done_at: 2026-12-04T08:29:31.460813931Z
---
Found by the pkg-audit round (lane pkgaudit2) rendering a resolution refusal over an index that skipped a version.

`ResolveError::UnsatisfiableBound`'s only spelling was "`{dependent}` demands `{name}` at {demanded}, above every offered version ({best})", backed by the variant's own doc ("the demanded version exceeds every offered one"). The answer it carries does not support that: a provider asked for `lib@2.0.0` whose offering runs 1.0.0 and 3.0.0 answers `Unoffered { best: 3.0.0 }` — the right taxonomy class — so the refusal told the user that 2.0.0 sits above 3.0.0. `StoreProvider::unserved` already refuses the sibling shape (the same version installed under another identity) for exactly this reason; only the gap stayed.

## Landed
The render branches on the relation the answer carries: a demanded version below the highest offering spells "`app` demands `lib` at 2.0.0, which the provider does not offer (highest offered: 3.0.0)", while the demanded-above-highest and empty-listing cases keep their words (a ds-cli e2e pins that spelling). Pins: `crates/ds-pkg/tests/registry.rs::a_demand_in_an_offering_gap_names_the_highest_rather_than_an_ordering` (index rows 1.0.0 and 3.0.0, demand 2.0.0) and the reseated `crates/ds-pkg/tests/provider.rs::the_remote_taxonomy_and_content_pass_through_the_seam`.
