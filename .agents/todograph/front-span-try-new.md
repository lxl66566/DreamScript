---
id: front-span-try-new
description: The u32::try_from(offset).expect spelling repeats 9+ times across ds-parse and ds-diag; one Span::try_new helper states the contract once
status: done
priority: 3
type: task
tags: [M1, refactor]
created_at: 2026-12-03T20:22:40.096656918Z
updated_at: 2026-12-03T22:00:41Z
---
Verified 2026-12-04 (lane front-review): ds-parse/src/lib.rs:336-389 and ds-diag/src/files.rs:189-404 repeat the expect('source overflows u32 byte offsets') at every Span/location construction. Each site is individually sound (Files rejects over-4GiB sources); the invariant should live in one helper.

## Landed (2026-12-04, lane smallfix)
Span::from_offsets(file, start: usize, end: usize) in ds-diag (files.rs, Span's own home that ds-parse already depends on) is the contract's one statement: Files::add_source refuses a source past the u32 byte-offset range, the constructor narrows both offsets, and # Panics records the refusal. The module-private source_offset(usize) -> u32 primitive serves files.rs's non-span bookkeeping (line_starts_of, the add_source/set_source lengths, the two test fixtures). All nine verified expect sites replaced, six in ds-parse and three in ds-diag. try_new was passed over: a try_ prefix promises a Result in Rust convention, and the contract is guaranteed upstream by Files, so the honest name is the plain constructor.
