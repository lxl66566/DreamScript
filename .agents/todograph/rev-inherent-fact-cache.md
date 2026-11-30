---
id: rev-inherent-fact-cache
description: "Inherent-fact registration bugs across the build cache: root-built payloaded owner, build-after-run false DS2052, double-import double registration"
status: in_progress
priority: 2
type: task
tags: [M7, linking, correctness]
assignee: lane-d4
created_at: 2026-11-29T21:43:25.845150581Z
updated_at: 2026-11-29T22:53:08.392337477Z
---
Found and recipe-verified by rev-slice-a while landing the payloaded-tag fact. (1) Building the producer package as a root (ds build with a main) in the same cache the consumer then builds in makes the consumer's linked inherent member over a payloaded-tag owner fail to lower (DS4009 impl item missing from the declaration tables); enum/struct owners in the same order are clean, in-process dep compiles are clean. (2) Build-after-run emits a false DS2052 shadowing warning for ANY linked inherent member (plain-struct repro), a served-prefix method replay versus fresh link pass mismatch. (3) Double-importing one package (import @lib (...) plus import @lib as u) double-registers inherent facts because the second surface build rebases spans onto a fresh FileId so fact-equality dedup misses, warning and poisoning later served compiles into DS4009. Diagnose the served-versus-fresh surface build paths and the FileId keying together; one family, likely one fix for the dedup key plus a payloaded-owner-specific leg for (1).
