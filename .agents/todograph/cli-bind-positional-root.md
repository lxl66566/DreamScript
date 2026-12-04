---
id: cli-bind-positional-root
description: The ds bind positional is named target while the --target flag owns target_triple; rename the positional to root like ds test
status: done
priority: 3
type: task
tags: [M7, cli]
created_at: 2026-12-03T20:22:53.812909156Z
updated_at: 2026-12-03T20:22:53.812909156Z
---
Verified 2026-12-04 (lane tooling-review): crates/ds-cli/src/bind.rs:26,40 name two different things 'target' in one subcommand's surface. Rename the positional to root (ds test's spelling for a package root); a surface rename with the flag text updated.

## Landed (2026-12-04, lane cliref)
The positional is `root` (help text and internal doc spellings follow; `entry_of` takes the root too). The `--target` flag keeps `target_triple`. Tests drive the binary positionally, so no test spelling changed; the tutorial already said `ds bind <entry-or-root>`.
