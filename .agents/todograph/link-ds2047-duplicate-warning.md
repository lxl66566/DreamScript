---
id: link-ds2047-duplicate-warning
description: DS2047 root-over-deps trait shadow warning emitted twice byte-identical for one shadowing pair
status: in_progress
priority: 3
type: task
tags: [link, diag]
assignee: lane-diagpair
created_at: 2026-12-07T22:02:46.271747961Z
updated_at: 2026-12-07T23:01:53.631888925Z
---
Minimal repro: probes/lane-linkprobe/d2-layer-adv (origin impls paint for bead; root app impls paint for bead and calls b.paint()).

Observed: warning[DS2047] printed TWICE, byte-identical, for one shadowing pair (origin's row shadowed by the root's own impl). By contrast DS2049 (d3-exercise-adv, the shadowed impl exercised internally) and DS2052 (c2-shadow-adv, inherent) each emit once for the same single-pair shape.

Expected: one warning per shadowing pair per compile.
