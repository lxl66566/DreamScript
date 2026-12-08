---
id: link-deinit-container-doors-ds4009
description: Linked deinit values refuse DS4009 at channel send, box store, and lambda capture (hook index cannot cross modules); checker accepts; scope death green
status: done
priority: 2
type: task
tags: [link, diag]
assignee: lane-deinitlink
created_at: 2026-12-07T22:02:55.032362425Z
updated_at: 2026-12-07T23:23:22.924378805Z
done_at: 2026-12-07T23:23:22.924378805Z
---
Minimal repro: probes/lane-linkprobe/f1-deinit-ok (producer @fkit exports `pub struct freed: ~Copyable { id: int, deinit { println(...) } }` + mk(); app main.ds) and f2-deinit-adv (spawn capture). box variant kept at f1-deinit-ok/box-adv.

Observed: the checker accepts every shape; lowering refuses DS4009 at three doors — `ch.send(freed { id: 2 })` ("a linked deinit-carrying channel payload ... the hook fact stamps the sending module's own function-table row, so a linked producer's hook index cannot ride it"), `box[freed](mk(3))` (same text, box class), and a spawn/lambda capturing the value (f2, "a lambda capturing a linked deinit value ..."). Plain scope death crosses green and fires the hook exactly once for producer-made and consumer-constructed values (trimmed f1: "took 1/made 2/free 1/free 2"). The tutorial documents the channel door working for deinit payloads ("a deinit-carrying payload stages its hook fact beside the span at the send, fired once at whichever door ends the wait") and the box door ("a deinit-carrying held value rides the container as one hook fact") — those sentences hold within one package and fail across the link.

Expected: the hook fact carries the producer's function-table identity the way member facts already do (the row's code identity rides item 80's fact "with the fact carrying code identity beside them"), so the three doors stage and fire at the consumer; absent that, the checker refuses the shapes at the crossing instead of accepting what the lower cannot represent.


## Machine ruling (machine-made, lane-deinitlink, 2026-12-08)

The container hook fact carries the hook's declaring-module identity beside the table index, so every door resolves the hook through the declaring module's own table exactly like the landed scope-death doors. The stamp keeps its word count and tags; the fact's index word becomes the module-scoped spelling: the FuncRef dep encoding's module word packed in the index word's high half (`func | dep_enc << 32`, 0 = the minting module), byte-identical for local defs. The VM stamp decodes unpack the packing and resolve a foreign encoding through the minting frame's dep list (the dep's install id and current row) — the same resolution the claim directory performs for scope-death hooks; ChanHook then mints with the producer's module id and row instead of the minting frame's.

## Landed (lane-deinitlink, 2026-12-08, commit 037780a0 on lane/r1-deinitlink)

The lower packs the dep encoding into the stamp index word (Hook::stamp_index, high half `module << 32`, low half the `$deinit` table index) at every container mint - stage.rs (the channel/list/map/arena/box-payload shared mint), ctor.rs (the list literal and box construction/store), callable.rs (the capture facts) - and lifts the three DS4009 refusals; a local hook packs zero high bits, so local mint bytes are unchanged (the regenerated ambient/std artifacts equal current main byte for byte, which pins that). The VM stamp decodes (cell.rs strip_hook_stamp and the chan send decode) unpack and resolve a foreign encoding through the minting frame's dep list to the declaring module's install id and current row (hook_identity; ModuleVersion gained dep_names, stamped by the loader) - the claim directory's foreign FuncRef resolution, one spelling for every door; ChanHook then mints with the producer's identity. Pins: the_container_doors_fire_a_linked_deinit_once (delivery, deadline loss, channel death, box displaced/taken, capture, plus the byte-identical local faces); suite 2932 passed 0 failed (ds-mod/ds-lower/ds-vm/ds-cli), fmt clean, clippy -D warnings clean on the touched packages. Residual: none known; the guarded (union-band) foreign fact rides the same packed index word, covered by the shared decode.