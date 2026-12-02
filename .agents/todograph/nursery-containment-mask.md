---
id: nursery-containment-mask
description: A nursery boundary's containment mask follows the fn's return union alone, so an early-ended nursery traps NurseryUncontained at run behind a clean check
status: done
priority: 3
type: task
tags: [M5, correctness, review]
created_at: 2026-12-01T13:34:52.603507209Z
updated_at: 2026-12-01T14:03:34.5629968Z
done_at: 2026-12-01T14:03:34.5629968Z
---
Found while landing the @std select round (lane J, 2026-12-01, recorded in docs/en/pitfalls/lowering.md): a nursery boundary's containment mask derives from the owning fn's written return union alone, so a fn that ends its nursery early and then returns a narrower type must still spell the union or every `cancel` payload traps `NurseryUncontained` at run behind a clean check. Next slice: diagnose whether the mask should follow the reaching returns (the checker's flow) or the refusal should land at the check naming the offending return, and land whichever is honest with a pinned e2e; the run-time trap behind a clean check is the defect either way.