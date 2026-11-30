---
id: rev-slice-g
description: "Slice G: pin pub import of @std re-exporting at a manifest root, S-sized verify-and-pin"
status: done
priority: 3
type: task
tags: [M7, linking]
assignee: lane-slice-g
created_at: 2026-11-29T21:05:15.039642076Z
updated_at: 2026-11-30T18:57:21.849626408Z
done_at: 2026-11-30T18:57:21.849626408Z
---
No test exercises a manifest root pub import @std (...) re-exporting to a dependent (grep finds only @std/csv fixture imports in ds-check/tests/resolve.rs:2572 and visibility.rs:220). Probe a manifest root pub import re-export first: if it passes, close with a pin beside the package tests; if it refuses, the reserved-package surface path in validate_member (resolve/package.rs:664 std_path special case) is the anchor.
