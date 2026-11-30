---
id: rev-hosted-answer-claim
description: A deinit-carrying answer from a synthesized lambda frame crossing a hosted combinator call loses its claim and never deinits
status: done
priority: 1
type: task
tags: [correctness, memory]
created_at: 2026-11-29T22:53:08.351827283Z
updated_at: 2026-11-30T12:37:50.032144358Z
done_at: 2026-11-30T12:37:50.032144358Z
---
Found by the rev-p2 rework (pre-existing on main): xs.map((x: int) => marked { n: x }) over [1, 2] fires no deinit hooks, while the identical declared-fn callee fires per element in-loop and a direct static call through the lambda value fires at scope end — the loss is specific to the hosted answer crossing for synthesized frames. The objects never reach rc zero and no dec ever fires, so the cycle collector does not see them either: a silent per-call leak. Diagnose the hosted answer hand-off for synthesized (lambda) frames versus planned fn frames — where the claim is staged and dropped — and fix so both spellings fire exactly once; pin with the differential deinit leg the corpus had to drop (the two spellings genuinely disagree today).
Parked 2026-11-30 at the stop order. Branch lane/claim-fix, worktree wt/claim-fix, HEAD a583d670 (tmp); read wt/claim-fix/HANDOFF.md before resuming. Premise correction: the card asymmetry (the lambda spelling leaks, the named fn spelling fires) did not reproduce on base 190fb254, both spellings leak silently. The draft is a DS4009 static refusal at the combinator call site for a callable whose return type carries deinit, compiled but never run, no tests; it is not the exactly-once fix the card asks for. Resume diagnosis first, then rule between landing the refusal and the real per-span claim seam.