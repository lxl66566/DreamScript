---
id: pkg-scoped-name-import
description: ds new @acme/util then importing the scoped package name answers "no member of the linked package"; low confidence, may be a spelling misunderstanding
status: open
priority: 3
type: task
tags: [pkg, parked]
created_at: 2026-12-10T20:32:06.31357789Z
updated_at: 2026-12-10T20:32:06.31357789Z
---
Review section 5.3, unnumbered and recorded at low confidence: a package made with `ds new @acme/util` could not be bound by an import in the probe - `@acme names no member of the linked package`. The review asks for a look at import grammar versus scoped names before believing it is a tooling defect. Parked: no reproduction beyond the one probe, and the doubt (a spelling misunderstanding) is recorded here. P3.
