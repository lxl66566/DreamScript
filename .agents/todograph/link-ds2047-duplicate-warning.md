---
id: link-ds2047-duplicate-warning
description: DS2047 root-over-deps trait shadow warning emitted twice byte-identical for one shadowing pair
status: done
priority: 3
type: task
tags: [link, diag]
assignee: lane2-diagpair
created_at: 2026-12-07T22:02:46.271747961Z
updated_at: 2026-12-08T03:13:49.47760111Z
done_at: 2026-12-08T03:13:49.47760111Z
---
Minimal repro: probes/lane-linkprobe/d2-layer-adv (origin impls paint for bead; root app impls paint for bead and calls b.paint()).

Observed: warning[DS2047] printed TWICE, byte-identical, for one shadowing pair (origin's row shadowed by the root's own impl). By contrast DS2049 (d3-exercise-adv, the shadowed impl exercised internally) and DS2052 (c2-shadow-adv, inherent) each emit once for the same single-pair shape.

Expected: one warning per shadowing pair per compile.

Landed (lane/r1-diagpair, fix(ds-check): the shadowing warning emits once per pair, 8b428cc7 after rebase onto main): the Loses arm dedupes at the emission point with a FxHashSet<(Span, Option<Span>)> keyed on (producer impl item span, winner span); repeat walks of the same pair stay silent. The "double emission" was actually two compiles each warning once — the mid package's cold compile (its @lib impl shadowed by the root's mid impl) plus the root compile's own pair — and the old render left the winner unnamed, so the two lines came out byte-identical; the dedup key is defensive against the same producer impl reached across two link paths. Tests: ds-cli single-path pin asserts exactly 1 warning per compile with the primary in app.ds, plus the layered test asserting 3 warnings with no two byte-identical. Full nextest -p ds-check -p ds-cli 1652/1652 after rebase (1645/1645 before), fmt and clippy -D warnings clean. Behavior note: cold run emits 3 warnings across three compiles, warm replay keeps the root compile's 1 warning with byte-stable output; DS2049's exercised-refusal path is unchanged (single emission, primary at the producer row, an error not a warning).