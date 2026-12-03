---
id: ambient-shared-middle-row
description: A middle package's inherent impl over an ambient-shared head rides no consumer row; the item 157 contract covers it, the lift reached only link-bound owners
status: open
priority: 2
type: task
deps: ["184"]
tags: [M7, M, sequenced]
created_at: 2026-12-02T21:22:07.258235071Z
updated_at: 2026-12-02T21:22:07.258235071Z
---
Residual flagged by the item 184 landing (2026-12-03, lane i157, commit 5907c39d): the consumer gate's origin-vs-third-party layer lifts link-bound owners through the lookup_type miss path, but an ambient-shared head resolves through the shared record instead, so a std-declaring middle package's own inherent impl over that head (e.g. `impl json { pretty }` in a dep) still rides no row to a consumer importing the middle package.

The item 157 ruling's contract sentence names ambient-shared heads explicitly (a package's inherent rows over own types, ambient-shared heads, and link-bound owners ride its member surface to every consumer that imports the package directly and binds the owner's name), and the landed crossing (2026-12-01) serves only the origin's own rows over those heads. The middle-package reading is the ruling's third-party layer applied to the shared record: serve the middle package's row where the consumer imports it directly, shadow it per the landed DS2052 order, refuse two third-party rows per the landed DS2048.

Next slice: admit the shared-record head through the third-party layer's admission order beside the link-bound lift, keep the origin's rows winning per the landed order, pin the middle-package row answering at a consumer and at both ambient readings, and the DS2048 tie over two middle packages.