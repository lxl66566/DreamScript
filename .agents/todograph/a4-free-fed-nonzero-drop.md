---
id: a4-free-fed-nonzero-drop
description: The dot-call free tier's fed_param != 0 path types no receiver expression at all; the resolver pins fed_param to 0 today, so the drop is a latent seam
status: open
priority: 3
type: task
created_at: 2026-12-02T21:59:14.649305427Z
updated_at: 2026-12-02T21:59:14.649305427Z
---
## Current state

tip ca81b233. In the dot-call free tier (crates/ds-check/src/type_of/call/select/route.rs:296), `let fed = (fed_param == 0).then_some(recv)` — when the recorded fed parameter is not 0, `fed` is `None` and `call_def` runs with no receiver; the receiver expression's `self.expr(recv, None)` is never reached in that path (the whole `if fed_param == 0` block above holds the only receiver typing), so its diagnostics and its lowering facts would silently vanish.

## Repro

Not reachable at this tip: every `DotRes::Free` registration pins `fed_param: 0` (crates/ds-check/src/resolve/file.rs:1385,1400,1414; the comment at resolve.rs:296 says capability parameters have no syntax yet). The drop is a latent seam keyed to that future syntax landing.

## Cause / owning site

crates/ds-check/src/type_of/call/select/route.rs:296 — the free tier falls through to `call_def(func, fed, ...)` without walking `recv` when `fed_param != 0`; every other dead-end in `dot_call` walks the receiver and arguments before returning.

## Next slice

When capability parameters gain syntax, the fed tier must type the receiver expression regardless of which parameter it feeds (its diagnostics and staged facts are load-bearing); until then a `debug_assert` or a walk in the fallthrough would keep the seam loud.
