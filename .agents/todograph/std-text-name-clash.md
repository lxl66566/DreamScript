---
id: std-text-name-clash
description: fixture enum case text collides with the std raw-text face trait at ambient.ds:1116, DS2005; ds-cli timeout a_multi_atom_winner fails since d9d5f1c7
status: open
priority: 2
type: task
tags: [regression]
created_at: 2026-12-12T05:21:42.935668288Z
updated_at: 2026-12-12T05:21:46.738421528Z
---
Main regression introduced by d9d5f1c7 (feat(stdlib): the raw text face), bisected by lane-fnparam on 2026-12-12 (machine-verified).

Failing test: ds-cli::timeout a_multi_atom_winner_adopts_its_enum_span_verbatim. The panic names the cause: the fixture declares enum shaped { num { n: int }, text { s: string } } and the case spelling text now collides with the std raw-text face trait at std/ambient.ds:1116, answering DS2005.

Next slice: decide whether the fixture renames its case or the trait name is reserved against enum case spellings; the re-seat touches only the fixture if the collision is the accepted cost of the trait name.
