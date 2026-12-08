---
id: r5comptimeaudit-const-refusal-voice
description: The dep-const evaluation borrows the comptime call's diagnostic voice, and one admission refusal carries the comptime error code
status: done
priority: 3
type: task
tags: [ds-comptime, diagnostics]
assignee: lane-diag-voice
created_at: 2026-12-05T14:49:11.207016127Z
updated_at: 2026-12-05T22:34:51.143417169Z
done_at: 2026-12-05T22:34:51.143417169Z
---

Landed (machine ruling 2026-12-06, lane/diag-voice): a dep const's evaluation answers in its own voice. `deinit_literal` reads `Owner.code`, so a deinit-carrying construction in an exported const answers DS2043 while the same gate on a comptime function answers DS2037 (the registry row gained the deinit sentence, the table regenerated through `ds doc --errors`). The embed gates take one site voice ([EmbedSite]): the comptime call keeps its call wording, the const path names the const's checked type and the initializer ('the const's checked type `()` is wider', 'an initializer answering anything else refuses here'), one wording source for both paths. `FenceVoice::install_refusal`'s const arm routes through `named_site` when the load error names a body, so a build error naming the second const parks that const's initializer (the unit test pins the const twin beside the comptime one). `site_refusal`'s secondary label names the const. Pinned by the deinit const probe, the unit-const voice probe, and the extended install-refusal test; ds-comptime 71/71, ds-diag 29/29, the ds-cli doc-drift and bind legs pass.

Fresh-eyes audit of the comptime layer (lane/r5-comptimeaudit). Three refusals on the dep-const path name the wrong seam while the source position is right.

- `deinit_literal` (`crates/ds-comptime/src/admission.rs:588`) hardcodes `ErrorCode::ComptimeEvalRefusal` instead of the owner's own code, so a deinit-carrying construction in an exported const reports DS2034 while every other dep-const refusal reports DS2043: `pub const r = res { id: 1 }` on a `~Copyable` `res` answers DS2034. Its `Owner.code` is the code every sibling refusal reads (`member_refusal`, `refusal`, `hole_gate`).
- `embed`'s refusals (`crates/ds-comptime/src/lib.rs:1429-1540`) spell the call site's voice — "the call's checked type `<ty>`", "a comptime function answering anything else" — and the dep-const path reads the same text, so `pub const u: () = { }` answers "the call's checked type `()` is wider" for a const initializer that names no call. One site voice parameter (call vs const initializer) would let the same gates keep one wording source.
- `FenceVoice::install_refusal`'s const arm (`crates/ds-comptime/src/lib.rs:798-805`) parks the primary on the first site's initializer for every load error, while its comptime twin reads the body the error names through `build_error_func`. A `LoadError::Build` naming the second const body therefore points at the first const's initializer; routing the const arm through `named_site(sites, func)` when the error names a body fixes it (the comptime voice's own pair is pinned by `an_install_refusal_points_at_the_owner_the_error_reached`, `crates/ds-comptime/src/lib.rs`).

Not urgent: each refusal still names a real source position and a real cause; the first two are wording/code consistency, the third is the belt fallback a module build check reaches.
