---
id: r3-structure-splits
description: "D5 the giant files: import.rs 3387 lines, call_impl near 2000, place.rs, bind.rs, the hand-copied Checked, the 39-armed record matches"
status: open
priority: 2
type: task
tags: [review-2026-12-01, refactor]
created_at: 2026-11-30T21:41:46.188978454Z
updated_at: 2026-11-30T21:41:46.188978454Z
---
Review 2026-12-01 item D5. Split the giants on real seams: crates/ds-check/src/import.rs (3387 lines; six word tables + four export walks), the ~2000-line call_impl, type_of/place.rs (2398), bind.rs (1665), the hand-copied 25-field Checked (twice), 13 records x 3 scopes as 39 near-identical match arms, six copies of the branch-join boilerplate (the last .err kept-arm miscompile came from exactly this), the thrice-repeated MemberField layout loop, bind_arm_pattern's 40-line twins. Follow AGENTS.md: split only on clear boundaries, keep workspace/crate edges coherent, tests are exempt from the length budget. Sequence after r2-check lands to avoid churning the same files.
