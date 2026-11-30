---
id: rev-b4
description: "B4: exhaustive match counts a value-tested member arm as covering the atom, checker passes and lowering DS4009; plus D2 double trait-redefine report"
status: open
priority: 1
type: task
tags: [review, correctness]
assignee: lane-e
created_at: 2026-11-29T20:34:54.013677114Z
updated_at: 2026-11-29T20:34:54.013677114Z
---
Review 2026-11-29 sections 4.1 B4 and 4.2 D2, order item 5. B4: enum e { foo(int), bar } with match arms foo(1) and bar passes ds check, ds run refuses with DS4009 whose message admits the checker accepted it; flow.rs:126-152 accumulates coverage unconditionally and pattern.rs:365-400 case_cover lets a value-tested arm cover the atom. A value-tested arm must not close the atom; require later no-test arms or a catch-all. D2: trait redefinition reports twice, the second from decls/reserve.rs:336-350 lacking the minor span; keep only the resolve report.
