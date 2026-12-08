---
id: probe-dup-claim-ambient-flood
description: A user tag/struct/alias claiming an ambient declared type's name is diagnosed inside ambient.ds before the DS2005 duplicate gate fires
status: in_progress
priority: 2
type: task
tags: [check, diag]
assignee: lane-dupclaim
created_at: 2026-12-07T20:39:16.675678429Z
updated_at: 2026-12-07T20:54:08.119334031Z
---
Fresh-eyes probe lane-probe, 2026-12-08, prebuilt ds (main, pre-fix binary).

A user type declaration claiming an ambient DECLARED type's name (enum/struct family) passes through the ambient re-check before the DS2005 duplicate gate fires, so the report is dominated by diagnostics pointing into std/ambient.ds. The enum spelling refuses immediately with no ambient noise; every other spelling floods.

Repros (ds check, one small script each):

- `tag io_err` alone: 3 errors, 2 primary spans inside ambient.ds (DS2045 `io_err::timed_out` names no member, at send_deadline/recv_deadline signatures) before the user's own DS2005. `struct io_err { x: int }`: same 2 ambient DS2045 + DS2005.
- `struct list { x: int }`: 130 errors, 1 primary user span; the ambient's `list[t]` type applications all refuse DS2001 "`list` constructs per its declaration, not by type application"; the buried DS2005 is one of 130.
- `struct json { x: int }`: 42 errors (34 DS2001, 6 DS2045, 1 DS2003, 1 DS2005), 1 primary user span, all through the json family.
- `struct str { x: int }` and `type str = int`: 13 errors each, 0 primary user spans; every ambient show impl's `str(self)` refuses DS2014 call-form ambiguous, the user's declaration gets no primary diagnostic at all.

Expected: the duplicate gate fires at collection before any ambient re-check (the enum spelling's behavior), so the report carries only the DS2005 at the user's span. Contrast probes that behave correctly: `enum io_err`, `enum list`, `type int`, `type json`, `trait show/ord`, `fn panic/println/fields` — all DS2005 immediately at the user's span.
