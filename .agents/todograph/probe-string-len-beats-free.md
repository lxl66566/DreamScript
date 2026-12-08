---
id: probe-string-len-beats-free
description: String .len() silently beats a coexisting user free fn while trim/to_upper/parse_int/contains/get/list-len/byte_len all honor the free-first contract
status: done
priority: 3
type: task
tags: [check, diag]
assignee: lane-shadow
created_at: 2026-12-07T20:39:33.974428971Z
updated_at: 2026-12-07T21:40:35.392961509Z
done_at: 2026-12-07T21:40:35.392961509Z
---
Fresh-eyes probe lane-probe, 2026-12-08, prebuilt ds (main, pre-fix binary).

The UFCS contract is free-functions-first when the free fn's first parameter takes the receiver's type. A user free fn over the same receiver wins the dot call for trim, to_upper, parse_int, contains, and get (verified by distinct answers at run), but the string's `.len()` member takes the call instead, silently, while list `.len()` and `.byte_len()` honor the free fn.

Repros (ds run, printed answers):

- `fn len(s: string) -> int { 99 }` + `"ab".len()` prints 2 (member won). `fn len(xs: list[int]) -> int { 99 }` + `[1, 2].len()` prints 99 (free won). `fn byte_len(s: string) -> int { 99 }` + `"ab".byte_len()` prints 99 (free won).
- Controls where the free fn wins, same shape: trim (LOCAL), to_upper (LOCAL), parse_int ("local"), contains (true), get (none).

Expected: one priority order. Either string `.len()` joins the free-first contract (the free fn takes the call) or the contract amendment names the inherent-member tier ahead of free functions and the other spellings follow; today the same probe shape answers two ways with no diagnostic.

Machine ruling (2026-12-08, machine-made, lane-shadow): the UFCS contract's one order is free-first, code-stated in the dot route ("tried free functions first, then trait and inherent methods") and tutorial-pinned. Re-verified on main 2f7f891c across every name the card lists: string len -> 99, list len -> 99, map len -> 99, byte_len -> 99, trim -> LOCAL, to_upper -> UP, parse_int -> local, contains -> true, get -> 7 — the user free fn takes the dot call everywhere; the card's string-len member-first face is stale on the current binary (the 2026-12-01 seam-prefix closure retired the ambient's flat `len` squat). The member tier still serves when no free fn claims (`"ab".len()` -> 2). Card closes satisfied; the regression pin `a_user_free_fn_wins_every_string_member_spelling` (e102930e, ds-cli std_members) holds the whole name family together at run level so no name can drift back member-first.
