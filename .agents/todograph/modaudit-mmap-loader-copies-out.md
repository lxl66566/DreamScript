---
id: modaudit-mmap-loader-copies-out
description: read_mmap copies the whole module out of the mapping, so the retained MappedModule serves only an unused bytes() accessor
status: open
priority: 2
type: task
tags: [ds-mod, performance]
assignee: lane-modaudit
created_at: 2026-12-04T07:31:30.71041873Z
updated_at: 2026-12-04T11:29:49.415864757Z
---
Fresh audit of the mmap path (lane/modaudit), against M7's cold-start requirement.

`ds_mod::read` copies every section out of the bytes it reads (`to_owned` names and template payloads, `Vec<u32>` code words, `Vec<Constant>` pools), so the mapping `read_mmap` keeps alive serves one accessor: `MappedModule::bytes`, which no caller in the workspace uses — every call site takes `into_module` and drops the map (ds-cli's run cache: `lookup_at`, `lookup_dep`, `lookup_shared_dep`). The consequences are an `unsafe fn` whose caller contract (the file is never truncated or rewritten under the map) is unobservable for every current use, an extra `munmap`, and a page-fault bill the parse pays without ever borrowing a page.

Two ways out, both structural and measurable only with the startup bench: (a) hand the code words out as `&[u32]` borrows into the map along a lifetime the installed module carries, which is what the crate docs name as the later loader pass and the reason the map is kept; or (b) make the safe `fs::read` + `read` the loader API and delete the mapping, keeping `read_mmap` for the borrow pass when it lands. (b) is the honest current shape; (a) is the M7 win. Decide with the cold-start bench (release, `flock -x`), not by inspection.

Load-path audit (fresh pass, lane/mmapaudit): both routes above stay as they are; the verdicts below are unchanged by this pass.

- Header order: magic (offset 0, DS4002), format version (4, DS4003), target class (5, DS4007), flags (6, DS4004) each refuse at their own byte; the source hash is verified only by `read_checked`, after the structural parse, because the source bytes are not in the file — the run cache instead pins `name`/`source_hash` against its demand.
- Section table: offsets and lengths are checked against the directory end and the map length with a checked add, and the canonical tiling (no gap, overlap, reordering, or trailing byte) is exact, so every accepted file is its own re-serialization. Zero-copy slices over the map live only inside `read`; nothing escapes it.
- Truncation/append: every cut refuses as a typed `ReadError`; an appended byte refuses at the first trailing offset. Empty file: memmap2 answers a zero-length mapping, so `read` refuses the magic.
- A mapping that shrinks or is rewritten in place after `read_mmap` returns is outside the type system: the `unsafe` contract states it and the single caller (the content-addressed, temp-plus-rename cache artifact) states it again. A rename-based replacement leaves the old mapping valid, so the loader stays sound on the in-tree discipline; a truncation landing before the map is a typed refusal.
- Alignment/endianness/word size: every field assembles from byte arrays, integers are little-endian by construction, and no word-typed slice or transmute touches the map. A declared count past the host `usize` refuses as `MalformedUleb`, the only word-size-dependent class.
- Lifetime: `MappedModule` keeps the map for `bytes()` alone; `into_module` drops it and the module owns every section (`tests/load.rs::the_module_outlives_the_mapping` deletes the artifact before re-serializing the module).

One hole in "never panics": `FrameLayout::new` panics past a `u32` word span, and the reader calls it. Reaching it needs a slot run of about 4 GiB, whose own reservation would abort first, and the loader refuses an over-wide layout (`FrameTooWide`) anyway, so no artifact inside the codec's 256-slot cap reaches it.
