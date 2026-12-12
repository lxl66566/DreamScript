---
id: test-main-composition-model
description: ds test on a package with fn main fails DS2005 on the synthesized main; package entries refuse top-level statements with a hint that points at the failing path
status: open
priority: 1
type: task
tags: [packages, cli, docs]
created_at: 2026-12-10T19:52:06.426972946Z
updated_at: 2026-12-10T20:05:45.499937525Z
---
## Current state
Review findings #6/#7 in docs/reviews/2026-12-11-language-and-dx-review.md. Repros in section 10: a package with main.ds + tests/a.ds fails every test with DS2005 `main is already defined`; a top-level println beside ds.pkg refuses DS1014 while the hint tells the user to run the file as the entry, which is exactly what fails. The tutorial says a ds.pkg beside the file makes the run a package run.

## Next slice
Investigate both mode boundaries (test synthesis vs package entry vs script mode), propose one coherent model with options and a recommendation. Settle the smallest unambiguous slice (fix the DS1014 hint lie at minimum) and record the model ruling as machine-made; the rest stays on this card.

## Lane findings, 2026-12-11 (smallest slice landed in lane/r12-httpport)

Landed slice (machine-made): the DS1014 hint no longer sends a manifest-beside file back to `ds run` — the exact action that fails. It now states the boundary and both real remedies: "top-level statements are legal only in a script entry file — no `ds.pkg` beside it; wrap them in a function body (a package entry declares `fn main`), or drop the `ds.pkg` to run the file as a script". Goldens updated; both remedies verified working end to end (crates/ds-parse/src/convert/mod.rs, crates/ds-cli/tests/goldens/entry/ds1014_top_level_statement.*).

### The model as implemented (all verified on this tree)

- One boundary rule everywhere: `package::reads_as_script(path)` = no `ds.pkg` beside the file. `ds run`, `ds check`, and `ds fmt` key the same reading; a bare file is the script entry, a file beside a manifest a package member.
- Script run (manifest-free): the entry parses with `script: true`; top-level statements fold into a synthesized `main` (`fold_script_main`); a written `main` beside script statements is DS1015.
- Package run (manifest beside): the entry file plus every walked sibling `.ds` compose into one namespace with `script: false`; the entry is a declared `fn main`. Top-level expression statements refuse DS1014; top-level `const`/`var` pass parse and check, but a USED top-level value refuses at lowering with DS4009 ("only functions and unit tags are lowerable at top level") — a checker-accepted program that cannot run. The const-plan seam is the known M3 boundary (pitfalls/lowering.md); the check-vs-lower mismatch stays open here.
- `ds test` composition (`package::test_members`/`compile_test`): the test file rides first with `script: true` (synthesized `main`), then every package member in the same namespace. A package whose own entry declares `fn main` therefore collides: every test fails DS2005 `main is already defined` (verified). A manifest-free root composes the test file alone and is unaffected.

### Recommended coherent model (machine-made recommendation)

1. Keep the manifest-beside signal as the single mode switch. It is uniform across verbs and matches the tutorial's sentence. Do not extend script syntax into package entry files: that would let the manifest change a file's language, not just its composition. The script alternative stays "drop the manifest" (the fixed DS1014 hint says exactly this).
2. Fix DS2005 at the synthesis seam, not in the package: in test compositions, name the synthesized entry a binder outside the package namespace (for example a `$test`-prefixed name) and have the runner's re-entry resolve that entry instead of `main`. The test entry is not the package entry, so its fold can never collide with a package member — including the package's own `fn main`. This fixes `ds test` on every runnable package at once (review finding #6). Rejected alternative: excluding the package's entry member from test compositions — it breaks the documented "the test reads the package's declarations in the one namespace" contract and still leaves a test file that declares its own `fn main` colliding with the package's.
3. Adjacent polish worth its own slices: (a) the composed-test DS2005 renders its primary span unlabeled and the defined/redefined story reads inverted; (b) the top-level-const DS4009 above — either a check-side refusal or lower-side support for planned consts should close the checker-accepted-yet-unlowerable gap.

Next slice: rename the test-synthesis entry. Seams: the fold's binder name in `fold_script_main`, `compile_test`'s script flag threading, and the re-entry's entry resolution in the run path.
