---
id: ambient-shared-middle-row
description: A middle package's inherent impl over an ambient-shared head rides no consumer row; the item 157 contract covers it, the lift reached only link-bound owners
status: done
priority: 2
type: task
deps: ["184"]
tags: [M7, M, sequenced]
created_at: 2026-12-02T21:22:07.258235071Z
updated_at: 2026-12-03T09:05:47Z
---
Residual flagged by the item 184 landing (2026-12-03, lane i157, commit 5907c39d): the consumer gate's origin-vs-third-party layer lifts link-bound owners through the lookup_type miss path, but an ambient-shared head resolves through the shared record instead, so a std-declaring middle package's own inherent impl over that head (e.g. `impl json { pretty }` in a dep) still rides no row to a consumer importing the middle package.

Landed (2026-12-03, lane mid-row): both halves of the gate now key on the compile's own leading member, the declaration every compile mints for an ambient-shared head. The producer's row walk (`InherentFact::member_facts`) exempts a def in the ambient prefix from the carried-fact gate, since an ambient head never rides a package's export surface; the consumer's gate (`Package::inherent_owner`) resolves the row's owner through the foreign registration or, on a miss, through the leading member's own declaration, and `admit_inherent_fact` resolves its owner def the same way. No fact field and no wire change: the leading member is the shared record the ambient already carries. Pins in `crates/ds-cli/tests/package.rs`: the middle row answering at a consumer and at both ambient readings, and the DS2048 tie over two middle packages; the landed origin/root layering and the ambient band's silent adoption answer unchanged. Probe note: an inherent impl over an enum-typed head (json) refuses its receiver at `inherent_accepts` (a union receiver includes atoms beside the owner), so the pins use `string_view`, the struct-shaped shared head.

Landed (2026-12-03, lane shared-enum): the enum half. A non-generic enum's name denotes the union of its case atoms, not one atom, so `inherent_accepts` now reads the owner's case atoms (`Decls::enum_case_atoms`, the conversion's own case-union read) and accepts the receiver whose solved set is that whole union; a struct or tag owner still accepts its single atom and a generic owner its applications. The rule stays exact rather than contained: a narrowed case value (`json_int`) or a union carrying an atom beside the cases (`json | string`) still refuses DS2013, because a crossed inherent member row carries no callee type to widen from — a case-typed receiver stages its payload alone while the body's receiver region is the whole tag-bearing enum, reproduced as a runtime arity trap before the rule kept it out. Pins in `crates/ds-cli/tests/package.rs`: the enum-shaped row answering at a consumer and at both ambient readings, and the beside-owner and narrowed-case refusals.

Residue for the coordinator: the ds-check src edit re-keys both checked-in dsmod headers (ambient and std) at the 16-byte build identity alone; payloads re-derived byte-identical (48071 and 47610 bytes), so the artifacts are deliberately not reseated here — reseat both over the merged tip.
