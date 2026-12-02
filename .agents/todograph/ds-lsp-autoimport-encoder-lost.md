---
id: ds-lsp-autoimport-encoder-lost
description: The composed std-members table loses encoder after the demo re-seat; two autoimport pins red on main
status: open
priority: 2
type: task
tags: [M7, lsp, regression]
created_at: 2026-12-02T02:33:03.448640167Z
updated_at: 2026-12-02T02:33:03.448640167Z
---
Verified 2026-12-02 on main tip (post the d64 demo-face merge e98ae805, found by the identity slice B lane, reproduced by the coordinator gate chain): ds-lsp autoimport is red twice — auto_import_offers_the_std_members_over_the_core_ambient panics at tests/autoimport.rs:271 (the offer for the unknown encode spelling never arrives) and the_std_members_table_reads_the_members_file_and_the_composed_faces panics at autoimport.rs:463 (encoder does not ride std_members() composed table; the members file empty-assert passed, so the composed half lost the row). The d64 lane retargeted both pins to encoder/json_as_int and reported ds-lsp green on its branch; on merged main they fail, so either the merged ambient/bundle regen dropped the codec face rows from the composed read or the retarget measured a different composition. Next slice: read std_members() composed-half construction against the bundle compile shape post demo re-seat; decide whether the codec face json traits (encoder/decoder) must ride the composed table or the pins retarget again; pin the offer end to end. LESSON for merge gates: the d64 merge gate chain lacked ds-lsp (stdlib surface change without an lsp leg) — add ds-lsp to the standard merge chain whenever the ambient or bundle members move.