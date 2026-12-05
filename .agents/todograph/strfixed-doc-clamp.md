---
id: strfixed-doc-clamp
description: "Re-key the stale str_fixed clamp docs: ids.rs's row doc and ambient.ds's extern doc still say the 0..=767 window over the 1074 the clamp and pin actually carry"
status: done
priority: 3
type: task
tags: [display, docs]
created_at: 2026-12-04T21:02:43.051796409Z
updated_at: 2026-12-05T14:04:01.436Z
---
Found during the show-spelling landing (2026-12-05, lane r1-show): the fixed-point formatter clamps at EXACT_FRACTION_DIGITS = 1074 (crates/ds-vm/src/native/scalar.rs, pinned by str_fixed_clamps_at_the_widest_exact_fraction at 1076 bytes), but the doc runs that describe the window still carried the older 767 figure. Both now state the measured window: `digits` rides 0..=1074 because the smallest subnormal `2^-1074` expands to the 1074th fraction place, the widest any f64 reaches.

The ambient edit regenerated the whole checked artifact family in the load-bearing order — `gen-std-identity`, then `gen-ambient`/`gen-ambient-dsi` and `gen-std-blob`/`gen-std-dsi`, then `gen-ambient-dsmod`/`gen-std-dsmod` — all over this lane's tree. `docs/en/reference.md` was re-dumped through `python3 tools/regen_docs.py` and stayed byte-identical: the extern run is a plain `//` comment the dumper never renders, and the rendered `str_fixed` member run carries no numeric claim.
