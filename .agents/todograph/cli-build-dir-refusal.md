---
id: cli-build-dir-refusal
description: ds build on a directory refuses with the raw OS error while ds run/ds check refuse the same input naming the one-file convention
status: done
priority: 3
type: task
tags: [cli, diag]
assignee: lane-clifix
created_at: 2026-12-07T22:04:57.289441865Z
updated_at: 2026-12-07T22:43:10.681581577Z
done_at: 2026-12-07T22:43:10.681581577Z
---
Found by lane-cliprobe, CLI verbs probe round r1 (2026-12-08, worktree r1-probe at 17dd921b): `ds build <pkg-root-dir> -o out.dsmod` refuses with `reading num: Is a directory (os error 21)` — the raw anyhow IO context — while the sibling verbs refuse the identical input with the convention-naming message (`ds run num` → ``num`` has no extension; ds run executes .ds sources and .dsmod modules`, `ds check num` → ``num`` is a directory; ds check reads .ds source files`). The build path skips the file-shape gate build.rs never had: package::open falls through manifest_beside (a directory has no manifest beside it) into the bare-specifier compile, which read(2)s the directory. JSON mode mechanically wraps it ({"kind":"refusal",...}) so the object carries the raw OS text too. Repro: `ds build probes/lane-cliprobe/c-art/num -o /tmp/x.dsmod` on the r1-probe worktree. Suggested slice: give build the same directory/extension pre-gate run and check use, naming the one-file convention (a .ds file inside the package root, beside the manifest). Probes kept uncommitted under probes/lane-cliprobe/.