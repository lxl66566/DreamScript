---
id: probe-string-len-beats-free
description: String .len() silently beats a coexisting user free fn while trim/to_upper/parse_int/contains/get/list-len/byte_len all honor the free-first contract
status: in_progress
priority: 3
type: task
tags: [check, diag]
assignee: lane-shadow
created_at: 2026-12-07T20:39:33.974428971Z
updated_at: 2026-12-07T21:29:59.47062044Z
---
Fresh-eyes probe lane-probe, 2026-12-08, prebuilt ds (main, pre-fix binary).

The UFCS contract is free-functions-first when the free fn's first parameter takes the receiver's type. A user free fn over the same receiver wins the dot call for trim, to_upper, parse_int, contains, and get (verified by distinct answers at run), but the string's `.len()` member takes the call instead, silently, while list `.len()` and `.byte_len()` honor the free fn.

Repros (ds run, printed answers):

- `fn len(s: string) -> int { 99 }` + `"ab".len()` prints 2 (member won). `fn len(xs: list[int]) -> int { 99 }` + `[1, 2].len()` prints 99 (free won). `fn byte_len(s: string) -> int { 99 }` + `"ab".byte_len()` prints 99 (free won).
- Controls where the free fn wins, same shape: trim (LOCAL), to_upper (LOCAL), parse_int ("local"), contains (true), get (none).

Expected: one priority order. Either string `.len()` joins the free-first contract (the free fn takes the call) or the contract amendment names the inherent-member tier ahead of free functions and the other spellings follow; today the same probe shape answers two ways with no diagnostic.
