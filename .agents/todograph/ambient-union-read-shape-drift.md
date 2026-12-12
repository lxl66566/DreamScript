---
id: ambient-union-read-shape-drift
description: A match over a net union inside while-in-nursery, composed into the ambient, breaks an unrelated probe's lowering; the is-form lowers clean
status: open
priority: 2
type: task
tags: [lower, bug]
created_at: 2026-12-11T06:39:58.466164589Z
updated_at: 2026-12-11T06:39:58.466164589Z
---
Found by the http-server-surface first slice (lane-http, 2026-12-11, base lane/r13-stdfurn tip). Machine finding, no author ruling yet.

Repro: with the @std http face composed into the merged ambient, `serve`'s accept loop spelled as a `match next { timeout => () ... net_other { msg } => () h => ... }` over `net_handle | net_err` — a match inside a `while true` inside a `nursery`, in ambient member source — makes an UNRELATED user probe's lowering refuse: `ds-lower`'s derive_show_cover_e2e `union_head_two_faces_dispatch_by_the_argument` (a trait dispatched over a `left | right` union by its document argument) fails with the M3 wording "a union member read is outside the M3 runtime contract (the value's checked type and runtime representation disagree)" while the checker accepted it. The `is`-narrowing form over the same union in the same position lowers clean, and the match form as USER code lowers and runs clean (the probe server httpd.ds ran the match spelling via `ds run` on the same tree), as does `lower_ambient` over the whole merged ambient with the match form (the dsmod generators wrote their artifacts). So the trigger is specifically ambient-member match-in-while-in-nursery composition perturbing the probe's shape/instance tables — a position-sensitive lowerer bug class, not a semantic error in the match form.

Bisect trail (all on the slice's tree, the single test as the oracle): empty http member passes; every helper function alone passes; `serve` with one spawn and no loop passes; four spawns without the loop passes; the loop with `is`-narrowing passes; the loop with the match fails; a dummy tail function after the failing `serve` does not rescue it. Minimal ambient delta: swap the accept loop's `if next is net_handle` for the five-arm match.

Landed workaround (machine-made, this slice): `serve` reads the accept union with `is`-narrowing. Risk noted: the workaround is positional luck, not a fix — any future ambient member that composes a match inside a while inside a nursery (a plausible server-shape spelling) can re-trigger the drift. The honest fix is a lowerer-side invariant over the shape/instance tables' ambient-composition sensitivity; whoever picks this card should start from the derive_show_cover_e2e oracle and the match-form `serve` as the ambient delta.

Close-out 2026-12-11 (machine, lane-http): the committed tree (restored `serve`, is-narrowing accept loop) re-verified against the oracle — `cargo nextest run -p ds-lower -E 'test(union_head_two_faces_dispatch_by_the_argument)'` green on lane/r13-http tip e2ee4895, and the full ds-lower suite green (2414 across ds-stdlib/lower/check/meta/mod/pkg/dsi/query/lsp plus 853 ds-vm, in-session). The committed module avoids the trigger; the bug stays open for the lowerer-side fix.
