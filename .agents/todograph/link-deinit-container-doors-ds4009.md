---
id: link-deinit-container-doors-ds4009
description: Linked deinit values refuse DS4009 at channel send, box store, and lambda capture (hook index cannot cross modules); checker accepts; scope death green
status: in_progress
priority: 2
type: task
tags: [link, diag]
assignee: lane-deinitlink
created_at: 2026-12-07T22:02:55.032362425Z
updated_at: 2026-12-07T22:57:05.00736358Z
---
Minimal repro: probes/lane-linkprobe/f1-deinit-ok (producer @fkit exports `pub struct freed: ~Copyable { id: int, deinit { println(...) } }` + mk(); app main.ds) and f2-deinit-adv (spawn capture). box variant kept at f1-deinit-ok/box-adv.

Observed: the checker accepts every shape; lowering refuses DS4009 at three doors — `ch.send(freed { id: 2 })` ("a linked deinit-carrying channel payload ... the hook fact stamps the sending module's own function-table row, so a linked producer's hook index cannot ride it"), `box[freed](mk(3))` (same text, box class), and a spawn/lambda capturing the value (f2, "a lambda capturing a linked deinit value ..."). Plain scope death crosses green and fires the hook exactly once for producer-made and consumer-constructed values (trimmed f1: "took 1/made 2/free 1/free 2"). The tutorial documents the channel door working for deinit payloads ("a deinit-carrying payload stages its hook fact beside the span at the send, fired once at whichever door ends the wait") and the box door ("a deinit-carrying held value rides the container as one hook fact") — those sentences hold within one package and fail across the link.

Expected: the hook fact carries the producer's function-table identity the way member facts already do (the row's code identity rides item 80's fact "with the fact carrying code identity beside them"), so the three doors stage and fire at the consumer; absent that, the checker refuses the shapes at the crossing instead of accepting what the lower cannot represent.


## Machine ruling (machine-made, lane-deinitlink, 2026-12-08)

The container hook fact carries the hook's declaring-module identity beside the table index, so every door resolves the hook through the declaring module's own table exactly like the landed scope-death doors. The stamp keeps its word count and tags; the fact's index word becomes the module-scoped spelling: the FuncRef dep encoding's module word packed in the index word's high half (`func | dep_enc << 32`, 0 = the minting module), byte-identical for local defs. The VM stamp decodes unpack the packing and resolve a foreign encoding through the minting frame's dep list (the dep's install id and current row) — the same resolution the claim directory performs for scope-death hooks; ChanHook then mints with the producer's module id and row instead of the minting frame's.