---
id: cell-eq-identity-row
description: "The cell's == identity compare: the word row the frozen abi table could not mint this round; land the compare and retire the cell-operand eq refusal"
status: open
priority: 2
type: task
tags: [M6, language]
created_at: 2026-12-01T22:13:28.950313274Z
updated_at: 2026-12-01T22:13:28.950313274Z
---
The equality decision's identity carve-out covers mutable cells; the cell[t] landing refuses cell operands at the checker (type_of/ops.rs equality_val) because the identity compare needs a new word row (a Ref-identity uop or native) and the abi native table was frozen to another lane during the cell round. Record: docs/en/design-decisions.md E2 landing note (2026-12-02). Next slice: mint the row when the abi thaws, route WordEq::Cell in ds-lower's eq plan, regenerate the pins if any kernel ever touches the compare, and flip the cell_face eq leg from the refusal fixture to a golden identity answer.