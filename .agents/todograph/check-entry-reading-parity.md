---
id: check-entry-reading-parity
description: ds check reads bare files library while ds run reads them script; the same bytes check clean and fail to run in the overlap
status: open
priority: 3
type: task
tags: [M7, cli, diagnostics]
created_at: 2026-12-02T22:06:50.899468646Z
updated_at: 2026-12-02T22:06:50.899468646Z
---
Evidence from the cli-parse-mode-parity round (2026-12-03, commit 6d8fc2aa): `ds run` reads a bare file as the script entry (top-level plain `const`/`var` fold into the synthesized `main`), but `ds check` reads every file library — ds-query's `ParseFile` compute hard-codes `ds_parse::parse` — so the two verbs answer different questions for the same bytes. A bare file holding a top-level `const a = 1` followed by `fn f() { a }` parses in both readings, checks clean (the package declaration view, where `f` reads `a`), and fails to run (the entry view, where the fold hides `a` from `f`, DS2004 then DS2002). `ds fmt` now keys the reading on `package::reads_as_script` (the beside-a-manifest signal, crates/ds-cli/src/package.rs), so fmt agrees with run on both sides while check stands alone.

Next slice: decide whether check's contract stays the package view (then the divergence is documented behavior, and the check docstring should say a bare entry file is checked as a package member) or follows the run reading for a manifest-free first file (then ds-query's parse compute needs a script-mode entry keyed on the same signal, crossing into crates/ds-query and crates/ds-check ownership). Either way the overlap files parse both ways with different trees, so any fix must key one decision point, not per-verb overrides, and keep `ds check` of a package (manifest beside the root) library exactly as the package compile reads it.
