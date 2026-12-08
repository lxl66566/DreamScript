---
id: link-trait-param-single-impl-ds2014
description: With one string impl, s.show() in a trait-typed body refuses DS2014 truly ambiguous between show and shows - bogus ambiguity
status: done
priority: 3
type: task
tags: [link, diag]
assignee: lane-traitparam
created_at: 2026-12-07T22:02:31.254428907Z
updated_at: 2026-12-07T22:46:48.297811474Z
done_at: 2026-12-07T22:46:48.297811474Z
---
Minimal repro: probes/lane-linkprobe/c3g-str-only (producer declares trait shows { fn show }, impl shows for string, `pub fn use_shows(s: shows) -> int { s.show() }`).

Observed: DS2014 "dot-call `show` is truly ambiguous between `show` and `shows`; qualify with `Trait::show`" at s.show() — the two named candidates are the member itself and the trait's own name. No second candidate fn exists; the trait name is not callable. With a local-head single impl (widget) the same body compiles green; with two impls the site instead hits the DS4009 of link-trait-param-dispatch-ds4009. Solo script reproduces (exit 1).

Expected: s.show() over a trait-typed hole resolves to the trait's member (or at worst refuses with a truthful missing-instance message), never a name-vs-trait-name ambiguity.
Machine ruling (machine-made, lane-traitparam, 2026-12-08): the DS2014 is a real two-trait ambiguity, not a resolver misread — the message's two names are trait names, not member-vs-trait-name: the ambient's `show` trait (`impl show for string` in crates/ds-stdlib/src/ambient.ds) and the user's `shows` both carry a member `show` instantiated for `string`, so a dot-call over the shared head has two survivors and the designed no-priority rule refuses (survivors beyond one are true ambiguity, never a priority order). The trait-typed parameter is incidental: with one instance the parameter solves to its instance set, the receiver devirtualizes to the concrete head, and the collision surfaces exactly as at any plain `"ab".show()` site in a program declaring such a trait (repro'd solo, no trait-typed param anywhere, same DS2014). Serving the annotated trait by preference would be a priority order — against the charter. Served faces pinned green end-to-end: the local-head single instance devirtualizes (c3-super-local 6, c3b-super-called 11), and the qualification escape `shows::show(s)` serves the string-head body through the trait-typed parameter (probes/c3j-qual-str: 2; the qualified site records the static dispatch with its declaring impl item). Landed 2026-12-08, lane-traitparam, commit 47495797: pins only — the two-trait collision refusing DS2014 with both trait names and the escape beside the qualified selection serving clean through the same parameter. No code change; the refusal already names the actual problem and the truthful escape.
