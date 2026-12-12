---
id: json-parse-error-member-path
description: JSON shape failures report only "parse at 0", not the failing member path, which makes large config debugging slow
status: open
priority: 3
type: task
tags: [std, diag]
created_at: 2026-12-10T20:32:06.239800969Z
updated_at: 2026-12-10T20:32:06.239800969Z
---
Review finding #26 (lane CLI probe): JSON shape failures report only `parse at 0`, not the failing member path, which makes large config debugging slow. This card is the json module's parse and shape-error path reporting; the derive side's part-dispatch spans have their own card (derive-driver-part-spans). P3.
