---
id: r3-scaffolding
description: C8 no ds new/init/link; ds.pkg hand-written; pin hashes copyable only from ds save output; ds save demands an existing manifest against H6
status: open
priority: 2
type: task
tags: [review-2026-12-01, cli, pkg]
created_at: 2026-11-30T21:41:46.199042934Z
updated_at: 2026-11-30T21:41:46.199042934Z
---
Review 2026-12-01 item C8. Scaffolding: ds new/init/link so a package does not start hand-written; the blake3 dep pins must not require copying from ds save output; ds save should generate the manifest (status.md M7 says core done but crates/ds-cli/src/save.rs:37 demands an existing one, against H6 "freezing what the script used into a generated ds.pkg"). Design the smallest face consistent with H6 before coding.
