---
id: string-face-additive
description: "Land the additive string face: the for-over-string arm yielding char, starts_with/ends_with, s.byte_len(), c.utf8_len(); scalar positions stay"
status: open
priority: 3
type: task
deps: [str-grapheme-index]
tags: [S, surface, plumbing]
created_at: 2026-12-04T18:00:51.871588834Z
updated_at: 2026-12-04T18:00:51.871588834Z
---
Lands the author's 2026-12-05 ruling (card str-grapheme-index). Additive, zero re-key: the for-over-string arm yields `char` (the checker's not-iterable diagnostic loses its "a string walks its char_at positions" clause); `starts_with(prefix)`/`ends_with(suffix)` answer bool over the byte-prefix facts; `s.byte_len()` answers the O(1) stored length; `c.utf8_len()` answers 1..4 for the byte-tier cursor. Pins: a for-walk over multi-byte text yields the right chars in order; `byte_len` equals the stored length; `starts_with`/`ends_with` over CJK and empty operands; `substring` never cutting a code point stays pinned. The tutorial's walk sentences move to the for form; grapheme/width members stay @std territory on measured pain.
