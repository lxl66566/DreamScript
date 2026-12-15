---
id: std-text-name-clash
description: fixture enum case text collides with the std raw-text face trait at ambient.ds:1116, DS2005; ds-cli timeout a_multi_atom_winner fails since d9d5f1c7
status: done
priority: 2
type: task
tags: [regression]
assignee: r15regress
created_at: 2026-12-12T05:21:42.935668288Z
updated_at: 2026-12-12T19:55:30.557604528Z
done_at: 2026-12-12T19:55:30.557604528Z
---
Main regression introduced by d9d5f1c7 (feat(stdlib): the raw text face), bisected by lane-fnparam on 2026-12-12 (machine-verified).

Failing test: ds-cli::timeout a_multi_atom_winner_adopts_its_enum_span_verbatim. The panic names the cause: the fixture declares enum shaped { num { n: int }, text { s: string } } and the case spelling text now collides with the std raw-text face trait at std/ambient.ds:1116, answering DS2005.

Next slice: decide whether the fixture renames its case or the trait name is reserved against enum case spellings; the re-seat touches only the fixture if the collision is the accepted cost of the trait name.

2026-12-13 (r15regress, machine ruling): Rename the fixture case, not the trait. Inspection shows no general reservation hazard special to `text`: the merged ambient composes every std face into the user program scope, and any ambient-declared name (trait, fn, atom) refuses a same-spelled user definition under DS2005 — `text` is one more owner under the duplicate-owner discipline d9d5f1c7 already ruled, not a new precedent, so nothing goes to design-decisions.md. Fix (e18b66ea on lane/r15-regress): the timeout fixture renames its enum case text to txt (match arm and label follow) with the reason beside the fixture. Evidence: nextest -p ds-cli binary(timeout) all pass, a_multi_atom_winner_adopts_its_enum_span_verbatim included.
