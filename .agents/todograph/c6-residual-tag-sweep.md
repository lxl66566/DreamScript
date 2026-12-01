---
id: c6-residual-tag-sweep
description: Decision-tag strings remain in ds-lower func messages, ds-comptime, a ds-stdlib test, and conformance/fixture comments - sweep the rest
status: done
priority: 2
type: task
tags: [review-2026-12-01, diag]
assignee: lane-p
created_at: 2026-11-30T22:36:29.564438749Z
updated_at: 2026-11-30T23:05:59.464431969Z
done_at: 2026-11-30T23:05:59.464431969Z
---
Residual from lane r2-cli's C6 sweep (2026-12-01): tagged decision strings remain outside that lane's territory - crates/ds-lower/src/func/{loop,op,calls,calls/ctor}.rs, crates/ds-comptime/src/lib.rs (~3 sites), crates/ds-stdlib/src/lib.rs:592 (a test), plus comment annotations in conformance/*.ds and crates/ds-cli/tests/fixtures. The repo rule bans references to external decision identifiers in user-facing text; the check/cli sides are already clean (commits 64beb4e2, 23999055, and the C6 sweep). Sweep the rest, regenerate any goldens through the harness's own invocation, and keep it one mechanical commit.
Done 2026-12-01 (lane r2-tagsweep, commit 77dec863): 13 message strings swept in ds-lower (loop 4, op 4, calls 1, ctor 1), ds-comptime (2), ds-stdlib test (1); 41 conformance/*.ds comment lines and 26 fixture comment lines shed the bracket tags (prose parenthesized ids like (M7)/(DS3001) stay, per the repo's comment convention); one pinned expectation found and fixed (ds-lower/tests/widen_span.rs dropped the [B2] the ds-check message no longer carries). No golden files pinned tagged strings; nothing regenerated. Tests: ds-lower+ds-comptime+ds-stdlib 893/893 pass (1 skipped); ds-cli negative_goldens+conformance+check 57/58 pass, the 1 failure is the checked-in ambient artifact refusal (pre-existing debt, not this sweep). Residual found, outside this lane's territory: ds-meta still tags its derive refusals (src/derive.rs 5 sites, src/derive/default.rs 2, tests/conformance_derives.rs 9 pinned expectations), and conformance/*.md (README.md, records-real-programs.md) still carry bracket tags.