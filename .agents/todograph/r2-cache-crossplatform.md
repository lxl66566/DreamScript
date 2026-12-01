---
id: r2-cache-crossplatform
description: R1 the run-cache key lacks the host triple; R2 registry rows split bare LF, CRLF clones break; R3 the dep cache layer run and test never share
status: done
priority: 1
type: task
tags: [review-2026-12-01, pkg, cache]
assignee: lane-g
created_at: 2026-11-30T21:41:35.058312987Z
updated_at: 2026-11-30T22:31:48.482301672Z
done_at: 2026-11-30T22:31:48.482301672Z
---
Review 2026-12-01 items R1/R2/R3 (crates/ds-cli/src/run_cache.rs:590-641 lacks os/arch; crates/ds-cli/src/source.rs:1280 makes conditional imports host-dependent; crates/ds-pkg/src/registry.rs:245-276 splits bare LF while manifest.rs:611 tolerates CRLF; RunCache's single ambient field folds deps under the root session so test.rs's shared layer has no consumer, contradicting status.md M7). Windows users hit all three. Pins per item; cache-key change needs a FORMAT_VERSION or domain bump so stale shared caches invalidate.
Done on lane/r2-cache: c64ca9c1 folds the host os/arch words into every run-cache/prefix fold (domains bumped to run-cache-v4 / dep-cache-v4 / dep-shared-v3 / prefix-dsi-v4) and keys the dep/shared folds by the dep compile's own composition, so run/test/artifact-walk/LSP share one dep tier; 2f2ffffc makes registry rows tolerate CRLF like the manifest parser. Tests: ds-pkg 92/92; ds-cli cache-family + conformance + the new e2e pair green; package-scoped gate 765/766 with the one failure pre-existing (doc gate: 609d62b6 added int.to_float/float.to_int without regenerating docs/en/reference.md — docs lane should regenerate, ds-cli/src untouched by it).