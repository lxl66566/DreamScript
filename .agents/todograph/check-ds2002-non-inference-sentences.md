---
id: check-ds2002-non-inference-sentences
description: "DS2002 (inference failure by registry) minted for two non-inference refusals: the place-root copyability gate and the .err empty remainder"
status: done
priority: 3
type: task
tags: [audit, ds-check]
assignee: lane-chkfixa
created_at: 2026-12-09T20:16:13.097196868Z
updated_at: 2026-12-09T20:59:46.507428938Z
done_at: 2026-12-09T20:59:46.507428938Z
---
Two refusal sentences whose meaning does not match the code they ride. DS2002 is pinned in docs/en/errors.md as "Inference could not pin a type; there is no `any` fallback", yet (1) the place-path copyability gate mints it: `m["k"] = r` with `r` a `~Copyable` binding refuses `error[DS2002]: a place path needs a copyable root; a ~Copyable value's field mutation composes with its deinit claim's own seam` (minting site crates/ds-check/src/type_of/place/assign.rs:126, ErrorCode::InferenceFailed; probe a14_map_store_moves.ds) — a place/linearity face, a DS3xxx-shaped refusal riding a DS2xxx inference code; and (2) the extraction difference walk mints it: over `int | none`, `u.ok((v: int) => v * 2).err((_) => ...)` refuses `error[DS2002]: .err leaves nothing: the handler consumed all of none | int` (probe b10_never_arm_widen.ds) — a set-algebra exhaustion face. The refusals themselves are correct; only the code registry mismatches. Expected: dedicated codes per face or widened registry wording; observed: DS2002 carries both sentences. Machine-made, 2026-12-10.

Landed 2026-12-10 (lane-chkfixa, lane/chkfix-a): the two faces stopped riding DS2002. The place-root copyability gate (`type_of/place/assign.rs`) now mints DS3010 PlaceRootNotCopyable — the linearity class the store's own refusal shape belongs to (a DS3xxx-shaped sentence riding a DS2xxx inference code was the mismatch). The extraction difference walk's empty remainder now mints DS2065 EmptyRemainder at all four minting sites of the face: the `.err`/`.ok` handler, `map_err`, the `?` propagation (`place/propagate.rs`), and `unwrap_or` over a bare `none` — one code for one face (a handler or propagation consumed every member; nothing survives to answer). Sentences, spans, and labels stay; only the codes move, and the pinning tests moved with them (`type_of.rs` `?` pin updated; new pins in `tests/extraction.rs` for the `.err`/`map_err`/`unwrap_or` shapes and `tests/maps.rs` for the place-root gate through the real stdlib ambient).
