---
id: path-fs-helpers
description: "No path/fs furniture: join, parent, file-name, is-dir, rename, and cwd are missing; scripts hand-build ${dir}/${name} and probe directory-ness via fs_list"
status: open
priority: 2
type: task
tags: [std, dx]
created_at: 2026-12-10T20:31:52.188793418Z
updated_at: 2026-12-10T20:31:52.188793418Z
---
Review finding #22 (the path family) with sections 5.1 and 6.2 evidence. Scripts hand-build `${dir}/${name}` (not cross-platform), probe directory-ness by attempting `fs_list`, and no rename or current-directory helper exists; 6.2 adds that there is no `path` type and no cwd. One @std fs/path seam covers join, parent, file-name, is-directory, rename, and cwd; the same finding's arg parser, map entry API, and generalized join fold into scripting-stdlib-gaps, and env mutation plus binary process capture stay out of this card's scope. P2.
