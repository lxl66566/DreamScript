---
id: pkg-manifest-drift-holes
description: "The manifest parser's drift holes: a malformed name/version also reports the key as missing, and a version-first order parses clean"
status: done
priority: 2
type: task
tags: [M7, S, package, manifest]
created_at: 2026-12-03T18:20:00.000000000Z
updated_at: 2026-12-03T10:41:00.000000Z
done_at: 2026-12-03T10:41:00.000000Z
---
Both found by the pkg-audit probes through `ds run` over a staged ds.pkg.

1. `version = "1.2.3.4.5"` (also `"1.02.0"`, also a bad `name`) reports the honest component-grammar diagnostic *and* a false `the manifest declares no 'version'` over a zero-width span at 1:1, because `Manifest::parse`'s post-pass reads the model slot (`version.is_none()`) rather than whether the key was written. The user sees two refusals for one break, one of them claiming the key is absent while the same output points at its malformed value.
2. `version` written before `name` parses clean: `parse` accepts the top-level keys in any order while `to_text` always emits name-then-version, so the file accepted as canonical is not the model's canonical bytes — the crate doc's "every non-canonical spelling ... is drift the parser reports" holds for the section order and inline-field order but not the top-level key order.

Fix shape: track whether each top-level key was seen (a field beside `name`/`version` in `State`, set before the value validates) and gate the missing-key diagnostics on it; refuse a `name`/`version` occurrence after the other key's section opened, or accept the order and document it. Pins in `crates/ds-pkg/src/manifest.rs`'s own tests.

Fixed 2026-12-03 (lane/pkg-resolve): `State` records each top-level key's whole-text offset when the key is written (`name_at`/`version_at`, set before the value validates), and the missing-key reports read those, so a malformed value carries its one component diagnostic. A `version` written before `name` now refuses with one diagnostic at the version key (`the top-level keys go `name` then `version`), so the accepted spelling is the one `to_text` emits; a lone `version` stays its own missing-key defect. Pins in crates/ds-pkg/src/manifest.rs: `a_malformed_top_level_value_reports_only_its_own_drift` and `a_version_first_top_level_order_refuses`. Probed through the real binary: `ds run` over `version = "1.2.3.4.5"` reports one DS4014 at the value, and over a version-first manifest one DS4014 pointing at the version key.
