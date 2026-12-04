---
id: abi-boundret-width-dup
description: The BoundRet overlay width lives in ds-vm's bound_answer_words behind a '_ => 1' catch-all; a new two-word return kind under-counts silently
status: done
priority: 2
type: task
tags: [abi, marshaling]
created_at: 2026-12-04T08:03:11.508466604Z
updated_at: 2026-12-04T08:32:35.859720177Z
done_at: 2026-12-04T08:32:34.763009349Z
---
## Current state

`ds_abi::BoundRet` owns the marshaling return kind, and its prose states each variant's overlay width (unit: no word, Int/Bool/Float: one, Str/Bytes: one boxed pair, Wide: two GP words). The width itself lives only in the consumer: `bound_answer_words` in crates/ds-vm/src/vm/execute/staging.rs matches `BoundRet::Wide => 2` and a `_ => 1` catch-all, and both the CALL and CALLT pre-invocation checks (`check_bound_call_site`/`check_bound_overlay`) size the caller's overlay from it.

`Wide` landed as the second wide kind (0f34a960) and the consumer was updated by hand. The next two-word kind added to the ABI compiles clean, falls into `_ => 1`, and the pre-invocation width check passes for a caller area one word short of the answer — the foreign call runs, then the answer's second word overwrites the word past the caller's overlay.

## Options

1. `BoundRet::answer_words(self) -> usize` in ds-abi beside `NativeShape::result_words`, and ds-vm's `bound_answer_words` deleted in favour of it (one authority, the shape the native table already uses).
2. Keep the consumer function but make the match exhaustive (no `_`), so a new variant is a compile error at the one place that must decide its width.
3. Both: the accessor plus an exhaustive consumer call.

Option 3 is the durable one; option 2 alone still leaves two readings of the same contract. The landing needs a ds-abi edit plus one ds-vm edit (`crates/ds-vm/src/vm/execute/staging.rs`), which the audit lane's file ownership excluded; the accessor alone would be an unused ABI item until the consumer switch lands.

## Pin

Whatever lands, a ds-abi test table over every variant (`Unit/Int/Bool/Float/Str/Bytes` = 1, `Wide` = 2) and a ds-vm test that a one-word-short caller area refuses a `Wide` answer before the foreign call runs.

## Landed (lane residburn, commit ea2e6424)

`ds_abi::BoundRet::answer_words` is the width authority now: an exhaustive `match`, `u8`, `#[must_use]`. `ds-vm`'s `bound_answer_words` is deleted; `invoke_bound`'s call-site check and `check_bound_overlay` both read the accessor, so a new two-word kind is a compile error at the ABI instead of a silent `_ => 1`.
Pins: `crates/ds-abi/tests/bound_answer_words.rs` (table over all seven kinds, one word each except `Wide` = 2); `crates/ds-vm/tests/bound_dispatch.rs` `a_wide_answer_answers_the_field_pair` (a root CALLT hands back both field words in declaration order) and `a_wide_answer_past_the_caller_area_refuses_pre_invocation` (a one-word area answers `StagingTooSmall { available: 1, needed: 2 }` for the CALL and `RetSpanTooWide { span: 2, caller_area: 1 }` for a called frame's tail ride, both before the foreign call runs). A root-level CALLT one word short refuses at the invocation seam's staging check rather than the overlay check, since a root frame has no original caller to size.
