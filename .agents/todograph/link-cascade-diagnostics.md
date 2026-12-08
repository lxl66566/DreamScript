---
id: link-cascade-diagnostics
description: After a DS4019/DS4021 import refusal, selection and per-use DS2004+DS2002 cascades flood; diagnostics scale with use sites not root causes
status: done
priority: 3
type: task
tags: [link, diag]
assignee: lane2-cascade
created_at: 2026-12-07T22:03:00.697029904Z
updated_at: 2026-12-08T03:17:32.232260958Z
done_at: 2026-12-08T03:17:32.232260958Z
---
Minimal repro: probes/lane-linkprobe/e4-stdmod-adv (`import @std/nope (thing)` — the module segment is missing) and e3b-alias-whole (one unbindable alias selection).

Observed: after the DS4019 module refusal the selection check still runs and adds "`thing` names no definition the imported surface exports" — a second diagnostic about a surface that does not exist. After a DS4021 unbindable-type refusal, every subsequent use of the refused name adds its own DS2004+DS2002 pair (e3b: 5 diagnostics for one root cause; family a's tree refusal: 11 diagnostics, most downstream of the two DS4021s). The flood shape scales with use sites, not root causes.

Expected: once the import row itself refuses, its selections and the refused names' downstream uses are silenced (or summarized in one note) — the root-cause diagnostic already names the import; per-use echoes are the checker re-reporting a poisoned binding.
handoff to lane2-cascade
Landed (lane2-cascade, commit a640d111): the refusal poison reuses the checker's existing poisoned-Val house mechanism. Package carries poisoned_names (per-file sets of names an import row refused to bind) and refused_rows (wholesale-refused import spans). Two poison shapes: a wholesale segment refusal (NoSuchMember/NoSuchModule) poisons the row plus every name it would bind; every validate_member refusal branch (missing, not exported, defaulted, unbindable shape, cross-package type) poisons the selection's bound spelling. poison_merged_refusals pre-poisons unserved merged-ambient @std rows and is wired into both entries (link_imports and the graph-less resolve_package), so script-mode runs and check runs stay aligned. resolve/file.rs skips a refused row's selection checks, and unknown_name/unknown_name_at return early on a poisoned name; the type_of name-resolution poison branch returns Val { poisoned: true } so call and operator positions over the refused name stay silent too (silencing DS2004 alone leaves the DS2002/"not callable" pair). Honest residual: `ds check` on a wholesale-refused @std row still reports the segment plus the selection pair (2 diagnostics), because the graph-less path's selection validation in resolve/file.rs import() has no poison hookup; `ds run` answers 1. Verified: e4-stdmod-adv 2 -> 1; a var/defaulted dep fixture 5 -> 2; an independent miss beside the refusals still reports its own. Pins: ds-check resolve.rs a_refused_selections_uses_stay_silent_and_independent_misses_report and a_wholesale_refused_row_answers_one_diagnostic (the analyze_over_linked_tree harness now threads resolve diags into analyze_resolved, matching the real pipeline); ds-cli a_plain_script_resolves_std_through_the_implicit_graph updated to the silent selection. Full nextest run over ds-check, ds-pkg, ds-cli: 1775 passed.
