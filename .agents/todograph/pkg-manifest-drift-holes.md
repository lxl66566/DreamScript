---
id: pkg-manifest-drift-holes
description: "The manifest parser's drift contract has two holes: a malformed name/version also reports the key as missing, and a version-first top-level order is accepted silently"
status: open
priority: 2
type: task
tags: [M7, S, package, manifest]
created_at: 2026-12-03T18:20:00.000000000Z
updated_at: 2026-12-03T18:20:00.000000000Z
---
Both found by the pkg-audit probes through `ds run` over a staged ds.pkg.

1. `version = "1.2.3.4.5"` (also `"1.02.0"`, also a bad `name`) reports the honest component-grammar diagnostic *and* a false `the manifest declares no 'version'` over a zero-width span at 1:1, because `Manifest::parse`'s post-pass reads the model slot (`version.is_none()`) rather than whether the key was written. The user sees two refusals for one break, one of them claiming the key is absent while the same output points at its malformed value.
2. `version` written before `name` parses clean: `parse` accepts the top-level keys in any order while `to_text` always emits name-then-version, so the file accepted as canonical is not the model's canonical bytes — the crate doc's "every non-canonical spelling ... is drift the parser reports" holds for the section order and inline-field order but not the top-level key order.

Fix shape: track whether each top-level key was seen (a field beside `name`/`version` in `State`, set before the value validates) and gate the missing-key diagnostics on it; refuse a `name`/`version` occurrence after the other key's section opened, or accept the order and document it. Pins in `crates/ds-pkg/src/manifest.rs`'s own tests.
