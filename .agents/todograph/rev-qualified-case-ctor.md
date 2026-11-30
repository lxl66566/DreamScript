---
id: rev-qualified-case-ctor
description: Qualified case construction through imports refuses DS2004 while bare case labels work everywhere the faces need
status: open
priority: 3
type: task
tags: [correctness]
created_at: 2026-11-29T23:12:11.757429908Z
updated_at: 2026-11-29T23:12:11.757429908Z
---
Found by rev-box-err-face as pre-existing and out of its scope: io_err::case style qualified struct-literal construction of an imported type's case refuses DS2004 through imports, while bare case labels work wherever the faces need them. Diagnose the qualified constructor resolution path through the import rows, decide whether the qualified spelling should resolve or stay refused with a truthful message naming the bare spelling, and pin accordingly.
