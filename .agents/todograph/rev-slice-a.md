---
id: rev-slice-a
description: "Slice A: the payloaded-tag layout fact round — TypeFact::PayloadedTag, consumer mint, producer tag-id adoption, dsi bump"
status: in_progress
priority: 1
type: task
tags: [M7, linking, correctness]
assignee: lane-f
created_at: 2026-11-29T21:05:02.793051364Z
updated_at: 2026-11-29T21:05:15.049178377Z
---
Payloaded tags cannot cross today: tag_fact admits AtomKind::Unit alone (crates/ds-check/src/import.rs:757-763), so the failure taxonomy (ambient.ds:1075 parse_err) and the any_err alias chain over the payloaded floor tags refuse at DS4021. Local model already treats a payloaded tag as a struct-shaped atom (reserve.rs:160-175 plus shape.rs:119-146): construction is call form, match is a struct pattern. Producer: extend of_def's DefKind::Tag arm (import.rs:580-581) with a payloaded variant answering TypeFact::PayloadedTag { fields, linear }, fields solved through the existing WordSolver/struct_fact path (import.rs:627-660); keep Tag for unit atoms; refuse tuple payloads at the fact exactly like shape.rs:128-140; the linear flag rides like Struct's (import.rs:215-218). Consumer mint: install_foreign_payloaded_tag beside install_foreign_tag (decls/foreign.rs:928-946), field walk mirroring install_foreign_struct (foreign.rs:25-73) and reserve.rs:160-175's products so construction and match work at the consumer. Tag-id agreement: adopt the producer's tag-table row id when one seeds (rows ride the surface, ds-cli/src/package.rs:1318-1323; the seed reads them at lowering, source.rs:1459 area) — check, never re-mint; the same machinery the linked-payloaded-case card needs (live instance in crates/ds-cli/tests/fixtures/toml_use). Wire: dsi payload version bump carrying the new row variant (ds-dsi encode/decode; surface rows listed at ds-dsi/src/lib.rs:14-38); re-seat ambient.ast/dsi/dsmod in the same commit. Self-reference through containers rides the existing co-derivation fixpoint (import.rs:520-556). Tests: producer exports parse_err/box_err; consumer constructs, matches bare and qualified arms, ?-propagates over a linked payloaded tag; the any_err alias crosses and serves box_err.of's signature; served-vs-fresh byte pin.
