---
id: cliaudit2-target-flag-parity
description: The --target spelling rides ds run and ds bind alone; ds build and ds test select artifact rows without it (env-only)
status: done
priority: 2
type: task
tags: [ds-cli, surface]
assignee: lane-clifix
created_at: 2026-12-04T04:39:31.00754244Z
updated_at: 2026-12-04T04:44:52.701413286Z
done_at: 2026-12-04T04:44:52.701413286Z
---
Evidence: `--target` (the DS_TARGET spelling) exists only on `ds run` (crates/ds-cli/src/run.rs:94) and `ds bind` (crates/ds-cli/src/bind.rs:38), both through package::apply_target_override (crates/ds-cli/src/package.rs:223). `ds build` and `ds test` resolve the same graphs (build via package::open at build.rs build_root; test via package::open_root at test.rs run_one) and select `[artifacts]` host rows without the spelling, so a toolchain whose fold needs correcting (the musl-to-gnu case ds-pkg/src/resolve.rs:834 documents) must set the env variable by hand there while `ds run --target` handles it inline. Proposed slice: thread the same `--target` flag through the other graph-resolving verbs (build, test), or record a ruling that the flag rides the verbs that drive installs alone and the env spelling serves the rest. Conditional imports stay keyed to the compiler's own words (ds-parse/src/cond.rs:48) either way, so the flag remains a same-host fold correction, never cross-target compilation. Re-key note: touching run-path sources re-keys the checked-in dsmods; reseat both over the final tree in the same commit.