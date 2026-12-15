---
id: corpus-net-err-show
description: "real_rest_fetcher.ds renders one scripted failure through the net_err show face beside describe_net: the rendering face never runs under the corpus gate"
status: done
priority: 3
type: task
tags: [conformance, corpus, std]
assignee: r18netshow
created_at: 2026-12-13T19:55:08.975526722Z
updated_at: 2026-12-13T21:24:08Z
done_at: 2026-12-13T21:24:08Z
---
# corpus-net-err-show

## Current state

The net_err show face (4429e323) renders the failure class so an error print interpolates the narrowed failure instead of spelling the five-arm match. It is pinned only by crates/ds-cli/tests/net_err_show.rs's inline-source suite (hermetic loopback), and real_rest_fetcher.ds:64 still hand-writes describe_net's five-arm match beside the show face's purpose — the corpus's one net-failing program never renders through the face.

## Next slice

real_rest_fetcher.ds's attempt trace carries one scripted failure's rendered class (`"${e}"`) for one deterministic golden line beside describe_net's own wording, so the corpus pins both renderings of the same failure once.

## Accept

One golden line added under the corpus gate, byte-pinned; no fixture changes; the matrix row re-classified CORPUS in the same landing.

## Landed (2026-12-14, lane r18-netshow, 2ea9721f2, base c1d9740a1)

real_rest_fetcher.ds's fatal trace leg carries the scripted failure's rendered class: `trace.push("class ${got}")` in the give-up-at-once branch — the plan's only fatal net failure, the legacy net_other — the golden adding one line, `class net_other { msg: "no route to host" }`, beside describe_net's own `net failure: no route to host` wording, with the summary's attempts count moving 12 to 13 from the trace length. Byte-pinned in conformance.rs from live runs (the golden literal moving to the raw-string hash delimiter for the quoted message), deterministic across repeated runs; the fixtures untouched; the coverage matrix row 7 re-classified CORPUS (the net_other class rendering; the floor labels stay suite-pinned) in the same landing. Gates: ds fmt --check clean on the program, nextest -p ds-cli -j 4 1079/1079 green under the shared lock.
