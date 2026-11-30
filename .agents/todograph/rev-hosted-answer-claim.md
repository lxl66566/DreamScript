---
id: rev-hosted-answer-claim
description: A deinit-carrying answer from a synthesized lambda frame crossing a hosted combinator call loses its claim and never deinits
status: in_progress
priority: 1
type: task
tags: [correctness, memory]
assignee: lane-b5
created_at: 2026-11-29T22:53:08.351827283Z
updated_at: 2026-11-29T23:12:11.765950081Z
---
Found by the rev-p2 rework (pre-existing on main): xs.map((x: int) => marked { n: x }) over [1, 2] fires no deinit hooks, while the identical declared-fn callee fires per element in-loop and a direct static call through the lambda value fires at scope end — the loss is specific to the hosted answer crossing for synthesized frames. The objects never reach rc zero and no dec ever fires, so the cycle collector does not see them either: a silent per-call leak. Diagnose the hosted answer hand-off for synthesized (lambda) frames versus planned fn frames — where the claim is staged and dropped — and fix so both spellings fire exactly once; pin with the differential deinit leg the corpus had to drop (the two spellings genuinely disagree today).
