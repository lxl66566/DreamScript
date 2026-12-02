---
id: r3-structure-splits
description: "D5 the giant files: import.rs 3387 lines, call_impl near 2000, place.rs, bind.rs, the hand-copied Checked, the 39-armed record matches"
status: in_progress
priority: 2
type: task
tags: [review-2026-12-01, refactor]
assignee: lane-d5
created_at: 2026-11-30T21:41:46.188978454Z
updated_at: 2026-12-01T21:00:06.749852779Z
---
Review 2026-12-01 item D5. Split the giants on real seams: crates/ds-check/src/import.rs (3387 lines; six word tables + four export walks), the ~2000-line call_impl, type_of/place.rs (2398), bind.rs (1665), the hand-copied 25-field Checked (twice), 13 records x 3 scopes as 39 near-identical match arms, six copies of the branch-join boilerplate (the last .err kept-arm miscompile came from exactly this), the thrice-repeated MemberField layout loop, bind_arm_pattern's 40-line twins. Follow AGENTS.md: split only on clear boundaries, keep workspace/crate edges coherent, tests are exempt from the length budget. Sequence after r2-check lands to avoid churning the same files.

Landed 2026-12-01 (lane C): `crates/ds-lower/src/shape.rs` 3180 -> 2548 lines, the module-wide tag-id table moved verbatim into the leaf module `shape/tag.rs` (653 lines: first-use minting, `id_taken`, `seed_served`, `tag_rows`, `seed_linked`, `id_owner` and their two tests); ds-lower green 826/1 skipped before and after, ambient dsmod resealed over the new source file's identity. Remaining seams unchanged: the ~2000-line call_impl, type_of/place.rs, bind.rs, the hand-copied Checked, the 39-armed record matches, the branch-join boilerplate, the MemberField layout loop.
Landed 2026-12-01 (lane P): `crates/ds-check/src/resolve/package.rs` 1719 -> 901 lines, the contiguous link pass (`link_imports`, `register_member`, `validate_member`, `unspellable_type`, `type_refusal`, the word-shaped ambient atom check, `bind_module_alias`) moved verbatim into `resolve/package/link.rs` as a second `impl Package` (821 moved lines byte-identical, no visibility widened); ds-check 562/562 and the ds-cli check/conformance targets green before and after. Remaining seams unchanged: the ~2000-line call_impl, type_of/place.rs, bind.rs, the hand-copied Checked, the 39-armed record matches, the branch-join boilerplate, the MemberField layout loop.Umbrella reopened for two split lanes this round: import.rs (lane-d5) and ds-lsp lib.rs (lane-d5-lsp); fresh sizes surveyed 2026-12-02: import.rs 2019, ds-lsp/src/lib.rs 3584, bind.rs gone, type_of/place.rs 1081