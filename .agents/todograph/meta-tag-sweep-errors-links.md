---
id: meta-tag-sweep-errors-links
description: ds-meta derive refusals still carry decision tags; errors.md entries lack tutorial links
status: done
priority: 2
type: task
tags: [review-2026-12-01, diag, docs]
assignee: lane-ab
created_at: 2026-12-01T00:15:56.804502676Z
updated_at: 2026-12-01T00:21:42.480075651Z
done_at: 2026-12-01T00:21:42.480075651Z
---
Two small residuals from the 2026-12-01 round, one lane, separate commits: (1) the ds-meta tag sweep the tagsweep lane flagged - crates/ds-meta/src/derive.rs (5 sites), crates/ds-meta/src/derive/default.rs (2), and the 9 pins in crates/ds-meta/tests/conformance_derives.rs still carry decision-number tags; sweep the message strings (keep semantics, drop the tags), update the pins in the same commit. (2) docs/en/errors.md entries are one-line meanings with no tutorial link - add a short pointer from the error families' entries to the tutorial section that teaches them (the tutorial's section anchors exist; markdown paragraphs single-line; no fence changes so the golden gate stays green).
Done on lane/r3-meta: 7a4f6deb sweeps all 18 decision-tag sites (derive.rs 7 incl. part_refused [G1, B9], default.rs 2, 9 conformance pins), nextest -p ds-meta 7/7. 406e5221 adds tutorial links the generated way: errors.md is ds doc --errors output pinned byte-for-byte by ds-cli doc::the_error_table_is_the_registrys_own_bytes, so the links live in ds-cli/src/doc.rs errors_reference() (one sentence per ErrorClass under the family heading) and errors.md was regenerated through the binary; error-table drift test and two_runs determinism green, clippy -D warnings clean. Family anchors: DS1xxx -> tutorial.md#values-and-bindings, DS2xxx -> #types-are-sets, DS3xxx -> #linearity, DS4xxx -> #modules-and-script-mode. Integration note: the_reference_is_the_dumpers_own_bytes is red on main independent of this lane - reference.md still carries the pre-merge header (ds doc > docs/en/reference.md) while the merged REFERENCE_HEADER emits python3 tools/regen_docs.py; the docs lane owes the regenerated reference.md, this lane did not touch it.