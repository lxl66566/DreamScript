---
id: rev-design
description: "Design opinions for the adjudication items: B6 two-hook cycle collector, B7 host-triple artifact selection, P2 combinator fusion lowering"
status: done
priority: 1
type: task
tags: [review, design]
assignee: lane-a
created_at: 2026-11-29T20:34:54.023891912Z
updated_at: 2026-11-29T20:52:13.582592409Z
done_at: 2026-11-29T20:52:13.575487291Z
---
Review 2026-11-29 order item 8 plus P2. Read-only investigation, no edits, no builds. Deliver a concrete recommendation per item: design, hot-path cost, migration/back-compat, test plan, and the strongest alternative rejected. B6: two-hook collector over crates/ds-vm/src/object/rc.rs (self-contained list leaks today, H4 is a growth-path stub). B7: native artifact target field never host-matched (ds-pkg manifest.rs:114-123, resolve.rs:600-640, ds-cli bind.rs:97-125). P2: fuse literal-lambda combinators into uop loops in lowering per the D3 charter promise (vm/host.rs call_hosted). Also scan P1 release-profile slot-check elision consumers for what must stay validated on host-assembled paths.
Adjudicated 2026-11-30 from the lane-a report (HEAD 5eaf2e9d). All four directions accepted; implementation queued as rev-b6-impl, rev-b7-impl, rev-p2-fusion; the P1 consumer boundary is recorded on rev-perf-vm. Report corrections: no for_each combinator exists (map/filter, then reduce/partition); validate_body checks canonicity/pool/FUNCF/RETSPAN but not slot operands against layout, so the elision boundary is the classification on rev-perf-vm; B7 wrong-target blobs already surface as a bind refusal at run start with the loader reason, the gap is diagnosis and multi-target expression, not silence.