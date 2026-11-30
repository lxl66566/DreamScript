---
id: fmt-bare-case-docs
description: ds fmt detaches the /// doc runs on an enum's bare cases, stacking them above the list and leaving one after the closing brace
status: open
priority: 2
type: task
tags: [M7, S, correctness]
created_at: 2026-11-29T03:49:25.01209903Z
updated_at: 2026-11-29T03:49:25.01209903Z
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
