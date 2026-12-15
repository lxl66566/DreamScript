---
id: trait-default-receiver-consume
description: A trait default body's receiver reads copyable in the affine walk, so a consuming dispatch off it passes check while the lowerer refuses or mis-runs the consume
status: done
priority: 1
type: task
tags: [check, linearity, diag]
assignee: r16trait
created_at: 2026-12-12T20:49:39.74359095Z
updated_at: 2026-12-12T21:08:21.45821148Z
done_at: 2026-12-12T21:08:21.45821148Z
---
A trait default member body's receiver reads its once-check fact (the fresh `Self` variable, copyable), so a consuming use of the receiver (a dot-call whose member's receiver row is `move self`) neither moves nor refuses: the affine walk's move test needs a non-copyable fact and the borrow-escape test needs one too. The lowerer's staging then disagrees: for a claim-carrying receiver it refuses the whole dispatch with DS4009 ("a consuming parameter staged from a borrowed claim-carrying value ... the checker accepted it"), and for a claim-free `~Copyable` receiver it lowers and runs, so a default body that consumes its receiver twice passes `ds check` and executes the affine violation silently (repro /tmp/r16chk-probe12.ds shape below; probes 11-13 from lane r16-chk, base 4a4a253c).

Repro verdicts: `trait releasable { fn free(move self) -> int  fn release(self) -> int { self.free() self.free() } }` over a `~Copyable` receiver: check clean, `ds run` refuses DS4009 when the receiver carries a `deinit`; with a claim-free `~Copyable` receiver (`struct token: ~Copyable { id: int }`) check AND run both accept. Spelling the bound as a trait super (`trait releasable: ~Copyable`) or a generic marker (`trait releasable[t: ~Copyable]`) changes nothing — neither marker reaches the receiver's binder fact (the trait walk mints `Self` with `fresh_var`, never through `push_generics`, so `linear_vars` never registers it).

Design options, in the order the evidence favors:
1. Conservative and small: the affine walk binds a trait default body's receiver as a borrowed window of unknown affinity — every consuming use of it refuses DS3005, the same refusal an inherent member's borrowed non-copyable receiver already takes (`impl handle { fn release(self) { take_handle(self) } }` refuses today). Member bodies never consume their own receiver; the dispatch consumes at the call site. A default body that needs a consuming receiver opts in by re-declaring the member in the impl (the impl's concrete facts already track moves precisely).
2. Precise and bigger: register the `~Copyable` marker on the trait's `Self` variable in `linear_vars` (the super spelling and the generic-marker spelling both), and re-walk default member bodies per impl the way the type walk's instance expansions re-walk them, so the concrete receiver's affinity and claims drive the moves. This restores consuming default bodies for bounded traits instead of refusing them.
Either option needs a regression pin in crates/ds-check/tests/linearity.rs for the double-consume default body and a pin for the bounded-trait consuming shape the chosen option allows.