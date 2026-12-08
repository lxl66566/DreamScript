---
id: link-trait-param-single-impl-ds2014
description: With one string impl, s.show() in a trait-typed body refuses DS2014 truly ambiguous between show and shows - bogus ambiguity
status: in_progress
priority: 3
type: task
tags: [link, diag]
assignee: lane-traitparam
created_at: 2026-12-07T22:02:31.254428907Z
updated_at: 2026-12-07T22:16:02.327661157Z
---
Minimal repro: probes/lane-linkprobe/c3g-str-only (producer declares trait shows { fn show }, impl shows for string, `pub fn use_shows(s: shows) -> int { s.show() }`).

Observed: DS2014 "dot-call `show` is truly ambiguous between `show` and `shows`; qualify with `Trait::show`" at s.show() — the two named candidates are the member itself and the trait's own name. No second candidate fn exists; the trait name is not callable. With a local-head single impl (widget) the same body compiles green; with two impls the site instead hits the DS4009 of link-trait-param-dispatch-ds4009. Solo script reproduces (exit 1).

Expected: s.show() over a trait-typed hole resolves to the trait's member (or at worst refuses with a truthful missing-instance message), never a name-vs-trait-name ambiguity.
