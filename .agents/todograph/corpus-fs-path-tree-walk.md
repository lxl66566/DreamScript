---
id: corpus-fs-path-tree-walk
description: "Migrate real_dir_sync.ds's hand-rolled path helpers onto the @std fs face: the face's composition facts never run inside a corpus workload"
status: done
priority: 2
type: task
tags: [conformance, corpus, std]
assignee: r16corp
created_at: 2026-12-12T21:11:47.933774381Z
updated_at: 2026-12-12T21:34:05.993502918Z
done_at: 2026-12-12T21:34:05.993502918Z
---
# corpus-fs-path-tree-walk

## Current state

The @std fs face (6d12994c, plus 05513510's drive-root ruling) is fixture-only. crates/ds-cli/tests/fixtures/fs_face.ds pins the face end to end — path_join's composition around fs_sep, the empty-part pass-throughs, the never-doubled join, path_parent/path_file_name's splits, the drive-root rows deriving the windows answer from fs_sep so the golden stays host-independent, then mkdir, fs_is_dir's three faces, the fs_rename round and the missing source's not_found — gated by crates/ds-cli/tests/fs_face.rs. Meanwhile the corpus's own tree-walk program re-implements the face: real_dir_sync.ds hand-rolls join_path (:50-52, hardcoding "/"), parent_of (:56-72), depth_of (:74-79) and the is_dir probe over raw fs_list (:102-105). The raw fs ops are corpus-covered (the mirror runs gated at crates/ds-cli/tests/conformance.rs:1150-1200), but no conformance file calls any @std fs member, so the face's composition facts — host-separator awareness, the drive-root parent, none over a bare name — never execute inside a real workload.

## Next slice

Swap real_dir_sync.ds's hand-rolled path helpers onto the @std face, keeping the program's stated invariant (relative paths printed only, so any root answers identically — the goldens stay host-independent). The drive-root rows stay fixture-side: they are windows-shaped and the corpus host is unix, and fs_face.ds already owns them. The helpers were the face's seed, so the mirror's plan output should be byte-identical; if any golden line moves, the diff is the composition fact the hand-rolled version got wrong.

## Program sketch

Unchanged program shape — seed the source tree, mirror it, clean scratch, resync, report — with the face's members at the seams:

```
const full = path_join(dir, name)        // was "${dir}/${name}"
const up = path_parent(rel)              // was the while walk over char indices
if fs_is_dir(full) { ... }               // was is_dir probing fs_list
```

walk_files/walk_dirs, the sync plan and the report keep their structure and their `// items:` staging. Accept: the corpus gate exercises path_join/path_parent/fs_is_dir inside the tree walk with pinned goldens; fs_face.ds and fs_face.rs unchanged.


## Landed (2026-12-13, lane r16-corpus, 2e04a689, base 363008f3)

real_dir_sync.ds rides the face: fs-facing joins through path_join, the copy parent seam through path_parent (bare name answering none), the walks probing fs_is_dir with every class on the false side. The printed labels keep their own /-separated rel_join so the goldens stay host-independent (path_join would print the windows separator on windows); the mirror plan output stayed byte-identical and the drive-root rows stayed fixture-side. Lowering fact met at the migration: a literal `true` arm over the bool | io_err probe union refuses DS4009 (member-test position), so the probe keeps a helper narrowing io_err onto the false side before the plain-bool if.