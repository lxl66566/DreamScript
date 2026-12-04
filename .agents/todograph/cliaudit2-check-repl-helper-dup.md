---
id: cliaudit2-check-repl-helper-dup
description: ds-cli check.rs privately duplicates the host-shared focus and query helpers repl.rs already publishes
status: done
priority: 3
type: task
tags: [ds-cli, dedup]
assignee: lane-clifix
created_at: 2026-12-04T04:39:25.615334015Z
updated_at: 2026-12-04T04:45:31.444184369Z
done_at: 2026-12-04T04:45:31.444184369Z
---
Evidence: crates/ds-cli/src/check.rs:246 defines `fn focus` byte-identical to crates/ds-cli/src/repl.rs:1437 (`pub(crate) fn focus`, the diagnostic sort key), and check.rs:287 defines `fn query` byte-identical to repl.rs:909 (`pub(crate) fn query`, the QueryError context wrapper). dev.rs already consumes the shared pair (`repl::query`, `repl::focus`), so check.rs is the one host holding private twins. Proposed slice: drop check.rs's two private copies and route through `crate::repl::{focus, query}` following the dev.rs precedent, or hoist the pair into a neutral shared module if the repl dependency direction reads wrong. Note the run-path source edit re-keys the checked-in ambient/@std dsmods: reseat both with the gen-ambient-dsmod/gen-std-dsmod examples over the final tree in the same commit. comment_refs budgets may only fall (deleting the two doc comments lowers or keeps the tier-2 counts).