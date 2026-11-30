---
id: r2-cli-semantics
description: C4 check/test/info disagree on empty and directory arguments, --entry dumps internal symbols; C6 user diagnostics carry decision numbers like [B2]/[G4]
status: open
priority: 1
type: task
tags: [review-2026-12-01, cli]
created_at: 2026-11-30T21:41:35.079823309Z
updated_at: 2026-11-30T21:41:35.079823309Z
---
Review 2026-12-01 items C4/C6. C4: bare `ds check` silently exits 0 having checked nothing; a directory argument prints the raw OS error; `ds info` answers zero bytes exit 0 on a file with no pub items; check/test/info treat missing args differently; `ds run --entry nosuch` dumps ~100 internal symbol names before the real entry. Decide and pin consistent required-argument and directory semantics across the three subcommands, and trim the entry-miss dump to the user's spellings plus did-you-mean. C6: the [B2]/[G4]/[F9.5]-style tags in ~100 user-visible messages (type_of/resolve) violate the no-external-doc-references rule; sweep them out and fix the DS3001 note that misreports an int var as ~Copyable. The 12-01 commits already retired phase words from comments - this is the diagnostic-text twin.
