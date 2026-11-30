---
id: fmt-bare-case-docs
description: ds fmt detaches the /// doc runs on an enum's bare cases, stacking them above the list and leaving one after the closing brace
status: done
priority: 2
type: task
tags: [M7, S, correctness]
assignee: r2b
created_at: 2026-11-29T03:49:25.01209903Z
updated_at: 2026-11-29T12:25:17.857022759Z
---
Found 2026-11-29 in the toml-driver lane: `ds fmt` mangles `///` doc comments placed on the bare cases of an enum. Running it over

```ds
pub enum toml_kind {
  /// A string.
  t_string
  /// An integer literal.
  t_int
  ...
  /// A table.
  t_table
}
```

moves every case's doc run above the case list (all of them stacking under the enum's own doc comment) and leaves the last one detached after the closing brace on the same line (`} /// A table.`) — the case docs lose their slots and the output is visibly broken. The payloaded-case doc runs render fine (the doc face's enum-payload slots), so the bug is the bare-case arm alone.

The lane's fixture worked around it by folding the per-case docs into the enum's head comment (`crates/ds-cli/tests/fixtures/toml_pkg/toml.ds`, the `toml_kind` declaration); once the formatter keeps a bare case's doc run on its case, the per-case docs can come back.

Landed 2026-11-29 (r2b): the bare case carries no parse-layer doc slot (the parse layer pins case names as slot-less by design, and it sits in the DS_BUILD_ID fold set), so the formatter recovers the run itself: `enum_case_docs` in `ds-fmt/src/decl.rs` walks the item's deep trivia by the parse layer's own member rule (contiguous own-line `///` lines ending directly above the case) and `write_enum` prints each run above its case at the case's indent; the tail migration in `render_item` skips exactly the recovered trivia, so nothing prints twice. Tuple-payload cases recover the same way (no payload fields hold slots for them either); struct-payload cases claim nothing, keeping the field slots. Gates: the byte-exact repro in `ds-fmt/tests/trivia.rs` (`bare_case_docs_print_on_their_cases`, several doc-carrying bare cases with the trailing case's run, a tuple case, a no-docs list, and the loose/plain-comment migration), a new POSITIVE fixture in `ds-fmt/tests/common/mod.rs` (108 now), and a doc-carrying enum decl in the generated sweep (`ds-fmt/tests/generated.rs`). Verified against pre-fix code: only the byte-exact repro fails on the mangled output — the idempotence/AST/comment-budget gates pass on it, because the budget is per-item and the mangled form keeps every comment inside the same declaration; placement regressions need a byte-exact fixture to be caught.

Residuals: the doc face (`ds doc`, `crates/ds-cli/src/doc.rs`) has no bare-case doc slot — a run above a bare case stays unlisted maintainer notes (its `case.field` entries cover only struct-payload fields); widening the face is its own decision. Separately, `ds fmt` drops a doc run placed above a one-line struct-payload case (the first payload field's doc slot claims it, but the inline payload print never shows field docs) — reproduced on ambient `json`'s shape, needs its own card. The toml_pkg fixture's head-comment workaround stays until the merge-time follow-up.
