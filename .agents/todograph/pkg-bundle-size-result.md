---
id: pkg-bundle-size-result
description: Package::to_bytes panics over a u32 member overflow while new/dir_package accept arbitrary members; return Result over BundleError
status: done
priority: 3
type: task
tags: [M7, pkg]
created_at: 2026-12-03T20:23:06.421074478Z
updated_at: 2026-12-03T21:57:03Z
---
Verified 2026-12-04 (lane tooling-review): crates/ds-pkg/src/package.rs:289-292 length() unwrap_or_else panics during to_bytes; the read side already models BundleError. Make to_bytes return Result<_, BundleError> (the caller path is short) or cap members at Package::new; saving a >4GiB tree must answer an error, not abort.

## Landed (2026-12-04, lane smallfix)
Package::to_bytes returns Result<Vec<u8>, BundleError> and Package::content_hash follows: a member set the framing cannot express has no content identity. BundleError gains MemberTooLarge {path, len} and TooManyMembers {count}, the length word is framed_length(len, path) refusing with the member named, and Store::install reports the new StoreError::Framing. The provider seam answers Fetched::Refused for an unframeable package, ds save maps the refusal into its own error, and the path-dep hash memo answers None. A real over-cap member would need the 4 GiB allocation, so the refusal is pinned at the framing word itself (framed_length, package.rs unit test); no test allocates.
