---
id: path-fs-helpers
description: "No path/fs furniture: join, parent, file-name, is-dir, rename, and cwd are missing; scripts hand-build ${dir}/${name} and probe directory-ness via fs_list"
status: done
priority: 2
type: task
tags: [std, dx]
assignee: lane-pathfs
created_at: 2026-12-10T20:31:52.188793418Z
updated_at: 2026-12-11T20:05:34.423743684Z
done_at: 2026-12-11T20:05:34.423743684Z
---
Review finding #22 (the path family) with sections 5.1 and 6.2 evidence. Scripts hand-build `${dir}/${name}` (not cross-platform), probe directory-ness by attempting `fs_list`, and no rename or current-directory helper exists; 6.2 adds that there is no `path` type and no cwd. One @std fs/path seam covers join, parent, file-name, is-directory, rename, and cwd; the same finding's arg parser, map entry API, and generalized join fold into scripting-stdlib-gaps, and env mutation plus binary process capture stay out of this card's scope. P2.


## Ruling (2026-12-12, machine, lane-pathfs)

- `fs_sep() -> string` (new total native): no existing native exposes the platform separator or a normalized path, and the ds-source path members need it to split and compose per-platform — treating `\` as a separator is total on windows (it cannot appear inside a filename) while unix keeps only `/`, so a literal `\` inside a unix name never splits.
- `fs_is_dir(path) -> bool | io_err` (new native): the card allowed ds-source, but the only ds-source probe is `fs_list` — finding #22's own anti-pattern — and its failure classes cannot honestly discriminate an unreadable file from an unreadable directory per host; the stat twin of `file_exists` is the honest face (missing path the false side, symlink followed).
- `fs_rename(from, to) -> () | io_err` (new native): the OS's own move (an existing destination file replaced, never a directory); path classes carry the source path.
- `fs_cwd() -> string | io_err` (new native): io_err per the failure-taxonomy convention; the failure names no path, so every class folds onto the `io_other` floor.
- `path_join`/`path_parent`/`path_file_name` (ds-source, the new @std fs member std/fs.ds): plain string-in/string-out, no `path` type; private helpers carry the `path_` prefix; the merged ambient composes the member as a tail append.

## Verdict

Landed on lane/r14-pathfs (rebased onto 9be30fcd, artifacts regenerated in the same commit): ABI rows and platform arms 53-56, world/effect rows, `@std/fs` module row, reference/status/tutorial rows, ds-cli `fs_face` e2e pins (tempdir cwd, every fact derived from `fs_sep()`), and the full artifact chain. Suites: ds-stdlib 41/41, ds-vm fsys 6/6, ds-cli fs_face/doc/check batches and the ambient_dsmod tail pin green; fmt + clippy clean on the touched crates.
