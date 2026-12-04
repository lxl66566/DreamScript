---
id: metaudit-comptime-install-refusal-voices
description: The slice-install refusal's fallback carries no span and a same-module callee miss words the slice itself as an uncarried module
status: done
priority: 3
type: task
tags: [ds-comptime, diagnostics]
created_at: 2026-12-04T07:40:46.890465524Z
updated_at: 2026-12-04T10:48:20.832471263Z
done_at: 2026-12-04T10:48:16.052081828Z
---
Fresh-eyes audit of the metaprogramming layer (lane/metaudit). The slice-install refusals now name the body the load error reached (`FenceVoice::world_refusal`, `unresolved_callee`), and two of their voices still park the wrong span or wording.

- `FenceVoice::install_refusal` (`crates/ds-comptime/src/lib.rs`, the load-error fallback) carries no span at all for the comptime voice: every other install refusal names the reached comptime function and the first call site, so a `ComptimeEvalRefusal` from a load error the fence cannot attribute answers with the message alone and no primary label.
- A same-module index past the slice's own function table refuses as `LoadError::UnresolvedCallee { module: <own module> }`, and `unresolved_callee`'s text reads "calls `<module>`, which the comptime slice does not carry" — the module is the slice itself, so the sentence names a module that plainly exists. The same-module arm should word the miss as an index the slice's table does not hold (the belt path a fn-value indirection takes), while a genuinely foreign module keeps the uncarried sentence.
- `FenceVoice::Comptime`'s `named_fn_span` fallback parks the *primary* label "the comptime function" on the first call site's span; the unresolved-callee arm already spells that fallback differently (the span labelled "the comptime call"). Unify the fallback's label with its span.

Pins: the in-module `an_install_refusal_points_at_the_owner_the_error_reached` test in `crates/ds-comptime/src/lib.rs` already drives a named and an unnamed voice, so each residual lands as one more assertion there.

Landed at `44845566`. The three voices now share one span seam (`comptime_refusal` in `crates/ds-comptime/src/lib.rs`): the body the load error reached, primary, and the first call site that evaluates it, secondary; a name the slice carries no body for parks the primary on that call site alone under its own label, so the fallback label matches its span. The load-error fallback reads the body a module build check names (`LoadError::Build`, every variant carrying one but `ChainIndex`) and falls back to the first call site otherwise, so a `ComptimeEvalRefusal` now carries the pair. An unresolved callee whose module is the slice's own reads "references function index N, an index the comptime slice's own function table does not hold" instead of naming an uncarried module, which a foreign module keeps byte-identical. Pins: `an_install_refusal_points_at_the_owner_the_error_reached` carries the same-module assertion, the fallback-label assertion, and the build-error pair beside its two voices.
