---
id: check-ds2002-non-inference-sentences
description: "DS2002 (inference failure by registry) minted for two non-inference refusals: the place-root copyability gate and the .err empty remainder"
status: open
priority: 3
type: task
tags: [audit, ds-check]
created_at: 2026-12-09T20:16:13.097196868Z
updated_at: 2026-12-09T20:16:13.097196868Z
---
Two refusal sentences whose meaning does not match the code they ride. DS2002 is pinned in docs/en/errors.md as "Inference could not pin a type; there is no `any` fallback", yet (1) the place-path copyability gate mints it: `m["k"] = r` with `r` a `~Copyable` binding refuses `error[DS2002]: a place path needs a copyable root; a ~Copyable value's field mutation composes with its deinit claim's own seam` (minting site crates/ds-check/src/type_of/place/assign.rs:126, ErrorCode::InferenceFailed; probe a14_map_store_moves.ds) — a place/linearity face, a DS3xxx-shaped refusal riding a DS2xxx inference code; and (2) the extraction difference walk mints it: over `int | none`, `u.ok((v: int) => v * 2).err((_) => ...)` refuses `error[DS2002]: .err leaves nothing: the handler consumed all of none | int` (probe b10_never_arm_widen.ds) — a set-algebra exhaustion face. The refusals themselves are correct; only the code registry mismatches. Expected: dedicated codes per face or widened registry wording; observed: DS2002 carries both sentences. Machine-made, 2026-12-10.
