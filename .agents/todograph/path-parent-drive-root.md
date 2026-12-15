---
id: path-parent-drive-root
description: "path_parent answers C: over a windows drive root where the addressable root is C:/; the doc pins only the unix case"
status: done
priority: 2
type: task
tags: [std, fs, windows]
assignee: r16std
created_at: 2026-12-12T20:17:45.816222932Z
updated_at: 2026-12-12T20:39:44.177021892Z
done_at: 2026-12-12T20:39:44.177021892Z
---
Fresh-eyes review (lane r15-review, 2026-12-13) P2 contract gap: on windows `path_parent("C:/x")` answers `C:` while the root spelling a caller needs is `C:/` (the doc pins only the unix case, `/x` answering `/`). The unix root rule works by trimming to the empty head and answering the separator; the drive-colon head skips that arm entirely. Fix sketch: when the trimmed head closes at the drive colon (`letter:` shape, windows only), answer head plus the host separator so the parent stays addressable like the unix root. Needs the windows fs pins to run (the fs_face suite is host-neutral today); record the ruling beside the face's separator paragraph.

Landed (2026-12-13, lane r16-stdfix, machine ruling): path_parent arms a drive-root rule only where the host separator is not / (fs_sep itself is the platform gate): a trimmed head of exactly two chars closing at the colon over one ASCII letter (char_compare against A-Z/a-z; multi-letter or digit heads never arm) answers head + separator, so C:/x and C:\x answer C:\ on windows while unix keeps the plain directory name C:/x -> C:, and the bare drive alone still answers none. The pin rides fs_face host-neutrally (three facts: the / spelling, the sep spelling, the bare drive) — the windows arm's own execution still needs a windows runner, recorded here as the standing gap. Commit on lane/r16-stdfix with the full artifact cascade and byte gates green (ds-stdlib 41 drift, ds-cli 181 incl. fs_face).