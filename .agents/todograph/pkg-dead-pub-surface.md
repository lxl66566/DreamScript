---
id: pkg-dead-pub-surface
description: Resolved::lock_bytes has only test callers and Store::dir has no production caller; document the deliberate seam or narrow visibility
status: done
priority: 3
type: task
tags: [M7, pkg]
created_at: 2026-12-03T20:23:06.437280397Z
updated_at: 2026-12-03T21:57:11Z
---
Verified 2026-12-04 (lane tooling-review): crates/ds-pkg/src/resolve.rs:416 is a 30-line deterministic serializer whose only callers are ds-pkg's own tests (the manifest is the lock, there is no lockfile); crates/ds-pkg/src/store.rs:126 Store::dir likewise. Mark lock_bytes as the deliberate future-lockfile seam in its doc, and narrow or document Store::dir.

## Landed (2026-12-04, lane smallfix)
Resolved::lock_bytes documents the deliberate future-lockfile seam in its doc: the manifest is the lock today, no lockfile format exists, and ds-pkg's own tests are the only callers until that serializer gains its consumer. Store::dir's callers are ds-pkg's integration tests (tests/store.rs's installed-files window, tests/provider.rs's remote scratch beside the root), which sit outside the crate, so the crate/pub(crate) narrowing cannot serve them; it documents the deliberate test-inspection seam instead, the doc naming Store::path_of as the production read path.
