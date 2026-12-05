---
id: r5comptimeaudit-const-refusal-voice
description: The dep-const evaluation borrows the comptime call's diagnostic voice, and one admission refusal carries the comptime error code
status: open
priority: 3
type: task
tags: [ds-comptime, diagnostics]
created_at: 2026-12-05T14:49:11.207016127Z
updated_at: 2026-12-05T14:49:11.207016127Z
---
Fresh-eyes audit of the comptime layer (lane/r5-comptimeaudit). Three refusals on the dep-const path name the wrong seam while the source position is right.

- `deinit_literal` (`crates/ds-comptime/src/admission.rs:588`) hardcodes `ErrorCode::ComptimeEvalRefusal` instead of the owner's own code, so a deinit-carrying construction in an exported const reports DS2034 while every other dep-const refusal reports DS2043: `pub const r = res { id: 1 }` on a `~Copyable` `res` answers DS2034. Its `Owner.code` is the code every sibling refusal reads (`member_refusal`, `refusal`, `hole_gate`).
- `embed`'s refusals (`crates/ds-comptime/src/lib.rs:1429-1540`) spell the call site's voice — "the call's checked type `<ty>`", "a comptime function answering anything else" — and the dep-const path reads the same text, so `pub const u: () = { }` answers "the call's checked type `()` is wider" for a const initializer that names no call. One site voice parameter (call vs const initializer) would let the same gates keep one wording source.
- `FenceVoice::install_refusal`'s const arm (`crates/ds-comptime/src/lib.rs:798-805`) parks the primary on the first site's initializer for every load error, while its comptime twin reads the body the error names through `build_error_func`. A `LoadError::Build` naming the second const body therefore points at the first const's initializer; routing the const arm through `named_site(sites, func)` when the error names a body fixes it (the comptime voice's own pair is pinned by `an_install_refusal_points_at_the_owner_the_error_reached`, `crates/ds-comptime/src/lib.rs`).

Not urgent: each refusal still names a real source position and a real cause; the first two are wording/code consistency, the third is the belt fallback a module build check reaches.
