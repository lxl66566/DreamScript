---
id: path-parent-drive-root
description: "path_parent answers C: over a windows drive root where the addressable root is C:/; the doc pins only the unix case"
status: in_progress
priority: 2
type: task
tags: [std, fs, windows]
assignee: r16std
created_at: 2026-12-12T20:17:45.816222932Z
updated_at: 2026-12-12T20:20:55.974972561Z
---
Fresh-eyes review (lane r15-review, 2026-12-13) P2 contract gap: on windows `path_parent("C:/x")` answers `C:` while the root spelling a caller needs is `C:/` (the doc pins only the unix case, `/x` answering `/`). The unix root rule works by trimming to the empty head and answering the separator; the drive-colon head skips that arm entirely. Fix sketch: when the trimmed head closes at the drive colon (`letter:` shape, windows only), answer head plus the host separator so the parent stays addressable like the unix root. Needs the windows fs pins to run (the fs_face suite is host-neutral today); record the ruling beside the face's separator paragraph.
