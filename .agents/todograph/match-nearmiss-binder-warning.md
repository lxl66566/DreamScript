---
id: match-nearmiss-binder-warning
description: A misspelled unit case in a match parses as a catch-all binder; as the final arm it silently swallows every value. Warn that the bare identifier is a binder
status: done
priority: 2
type: task
tags: [check, diag]
assignee: lane-polish
created_at: 2026-12-10T20:31:55.564357878Z
updated_at: 2026-12-10T21:28:43.032861313Z
done_at: 2026-12-10T21:28:29.414607465Z
---
Review finding #16. A bare identifier that is not a declared unit case parses as a catch-all binder: `/tmp/dsprobe-me/typo2.ds` matches a misspelled `green` and prints `blue`; an arm after the binder rejects DS2045 naming `never`. The form is coherent with the 2026-11-15 match rulings (card 14), so this is a checker warning only - a bare lowercase identifier that near-misses a known case label is reported as a binder, not a case - never a semantic change. P2.
Landed on lane/r12-polish (commit 89eede3e, rebased onto b5406aee): DS2066 warning, checker-level. Trigger: an unused bare binder in an arm position (no annotation) either nears a visible case label of the scrutinee in spelling (house nearest(), Levenshtein within len/3 at least 1) or alone swallows exactly one untested payload-less case of a pure unit enum; the message names the case and the spelling that tests it. A used binder, an annotation, the optional's none-swallow arm, and mixed-shape enums stay silent (the taxonomy fixture's other-catchall verified clean). Freshness is approximated by the unused-binder gate: a shadowing reuse reads as deliberate, an unused fresh-name binder as a suspected misspelling. ds check now gates fatality on severity so a warning reports without failing the check, matching the run path. Pinned in crates/ds-check/tests/near_miss_binder.rs and crates/ds-cli/tests/check.rs; the review probes (blu over {red, green}) warn end to end.