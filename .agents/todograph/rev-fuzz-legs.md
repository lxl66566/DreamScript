---
id: rev-fuzz-legs
description: "Fuzz coverage legs: ds-fmt idempotence target, a parse-to-run differential oracle leg, and a ds.pkg manifest/registry line-file parser target"
status: done
priority: 2
type: task
tags: [review, fuzz]
created_at: 2026-11-29T20:35:02.034254887Z
updated_at: 2026-11-30T12:07:41.942546681Z
done_at: 2026-11-30T12:07:41.942546681Z
---
Review 2026-11-29 section 4.3. fuzz/ has six targets but none for ds-fmt idempotence plus AST preservation, none for the check-plus-lower-plus-run pipeline against an interpreter oracle (the DS4009 class of checker-lowerer gaps currently hides), none for the hand-written ds.pkg line-file parsers even though malformed-input regression cases exist. Add the cheapest legs first; keep in-fuzz memory sane.
Parked 2026-11-30 at the stop order. Branch lane/rev-fuzz, worktree wt/rev-fuzz, HEAD 96892571 (tmp); read wt/rev-fuzz/HANDOFF.md before resuming. On the branch: 054f69f2 the ds-fmt idempotence leg, 9cc043e5 the ds-pkg row parser leg, both green under nextest mirrors and bounded libfuzzer smoke. Unfinished: the parse-to-run differential leg is a half-finished draft inside the tmp commit (40 of 120 mirror runs passing), a too_many_lines warning and a leftover in check_gen.rs, and the fuzz.yml wiring. A real ds-fmt defect was found and queued as rev-fmt-doc-dup.