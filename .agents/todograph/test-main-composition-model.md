---
id: test-main-composition-model
description: ds test on a package with fn main fails DS2005 on the synthesized main; package entries refuse top-level statements with a hint that points at the failing path
status: in_progress
priority: 1
type: task
tags: [packages, cli, docs]
assignee: lane-http
created_at: 2026-12-10T19:52:06.426972946Z
updated_at: 2026-12-10T19:53:17.014898308Z
---
## Current state
Review findings #6/#7 in docs/reviews/2026-12-11-language-and-dx-review.md. Repros in section 10: a package with main.ds + tests/a.ds fails every test with DS2005 `main is already defined`; a top-level println beside ds.pkg refuses DS1014 while the hint tells the user to run the file as the entry, which is exactly what fails. The tutorial says a ds.pkg beside the file makes the run a package run.

## Next slice
Investigate both mode boundaries (test synthesis vs package entry vs script mode), propose one coherent model with options and a recommendation. Settle the smallest unambiguous slice (fix the DS1014 hint lie at minimum) and record the model ruling as machine-made; the rest stays on this card.
