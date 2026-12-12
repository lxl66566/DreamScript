---
id: pkg-scoped-name-import
description: ds new @acme/util then importing the scoped package name answers "no member of the linked package"; low confidence, may be a spelling misunderstanding
status: done
priority: 3
type: task
tags: [pkg, parked]
assignee: lane-wording
created_at: 2026-12-10T20:32:06.31357789Z
updated_at: 2026-12-11T19:35:53.838175874Z
done_at: 2026-12-11T19:35:53.838175874Z
---
Review section 5.3, unnumbered and recorded at low confidence: a package made with `ds new @acme/util` could not be bound by an import in the probe - `@acme names no member of the linked package`. The review asks for a look at import grammar versus scoped names before believing it is a tooling defect. Parked: no reproduction beyond the one probe, and the doubt (a spelling misunderstanding) is recorded here. P3.

Machine ruling, 2026-12-12 (machine-made, lane-wording): the probe's spelling was the misunderstanding half and the scaffold's acceptance the real defect half. The import path's sigil form reads the first segment as the package stem and the rest as member selectors (`import @dep/d` binds package `@dep`, member `d` — verified working, exit 0), and a multi-segment name is plain, the whole path the package's own name (`ds new acme/util` + `import acme/util (add)` — verified working, exit 0); no import spelling can produce the link name `@acme/util`, so `import @acme/util (add)` refused `@acme names no member of the linked package` (DS4019), reproduced end to end from `ds new @acme/util` through `ds link`. The defect: the scaffold accepted a name the link grammar can never bind and minted a dead manifest. Fix landed: the package name grammar keeps the `@` sigil on a single segment (`ds-pkg::valid_name`), the scaffold refusal names the grammar, and `ds new @acme/util` now refuses at creation. The doc sentence the card asked for: reference.md documents no imports, so the sentence went beside the documented import grammar in tutorial.md (the path's name-half rule, sigil = single stem, multi-segment = plain).
