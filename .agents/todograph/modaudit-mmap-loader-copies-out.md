---
id: modaudit-mmap-loader-copies-out
description: read_mmap copies the whole module out of the mapping, so the retained MappedModule serves only an unused bytes() accessor
status: open
priority: 2
type: task
tags: [ds-mod, performance]
assignee: lane-modaudit
created_at: 2026-12-04T07:31:30.71041873Z
updated_at: 2026-12-04T07:31:30.71041873Z
---
Fresh audit of the mmap path (lane/modaudit), against M7's cold-start requirement.

`ds_mod::read` copies every section out of the bytes it reads (`to_owned` names and template payloads, `Vec<u32>` code words, `Vec<Constant>` pools), so the mapping `read_mmap` keeps alive serves one accessor: `MappedModule::bytes`, which no caller in the workspace uses — every call site takes `into_module` and drops the map (ds-cli's run cache: `lookup_at`, `lookup_dep`, `lookup_shared_dep`). The consequences are an `unsafe fn` whose caller contract (the file is never truncated or rewritten under the map) is unobservable for every current use, an extra `munmap`, and a page-fault bill the parse pays without ever borrowing a page.

Two ways out, both structural and measurable only with the startup bench: (a) hand the code words out as `&[u32]` borrows into the map along a lifetime the installed module carries, which is what the crate docs name as the later loader pass and the reason the map is kept; or (b) make the safe `fs::read` + `read` the loader API and delete the mapping, keeping `read_mmap` for the borrow pass when it lands. (b) is the honest current shape; (a) is the M7 win. Decide with the cold-start bench (release, `flock -x`), not by inspection.
