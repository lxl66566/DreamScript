---
id: workspace-clippy-gate
description: "The one true workspace clippy gate reads zero; the last residue was three ds-comptime warnings, cleared in one style pass"
status: done
priority: 2
type: task
tags: [tooling, lint, CI]
assignee: lane-clippy-workspace
created_at: 2026-12-02T13:44:56Z
updated_at: 2026-12-02T13:44:56Z
done_at: 2026-12-02T13:44:56Z
---
The gate is `cargo +stable clippy --workspace --all-targets --all-features -j 4 --keep-going -- -D warnings` (cargo flags before the `--`, under the CI-pinned stable). Measured on pristine main ef524d05 in a lane worktree: 21 packages checked, one crate red — `ds-comptime` with 3 warnings (`lib.rs:1398` unnested_or_patterns, `lib.rs:1158` overly_complex_bool_expr on a `|| true` left in the member-body admission, `lib.rs:1175` unused_self on `member_refusal`). Every other crate, ds-cli's 100 test/example targets included, reported zero. Landing clears the three: the or-pattern nests inside the one `Some(...)`, the dead `|| true` wrapper and its unused `inside` binding go (the inner pair dedupe is the whole rule), and `member_refusal` moves beside the file's other free helpers. After: 0 warnings across all 21 packages, gate exit 0, ds-comptime nextest 47/47. The ds-comptime edit rides `BYTECODE_CRATES`, so the checked-in `ambient.dsmod` and `std.dsmod` headers re-key and the coordinator reseats them at landing.
