---
id: corpus-net-err-show
description: "real_rest_fetcher.ds renders one scripted failure through the net_err show face beside describe_net: the rendering face never runs under the corpus gate"
status: open
priority: 3
type: task
tags: [conformance, corpus, std]
created_at: 2026-12-13T19:55:08.975526722Z
updated_at: 2026-12-13T19:55:08.975526722Z
---
# corpus-net-err-show

## Current state

The net_err show face (4429e323) renders the failure class so an error print interpolates the narrowed failure instead of spelling the five-arm match. It is pinned only by crates/ds-cli/tests/net_err_show.rs's inline-source suite (hermetic loopback), and real_rest_fetcher.ds:64 still hand-writes describe_net's five-arm match beside the show face's purpose — the corpus's one net-failing program never renders through the face.

## Next slice

real_rest_fetcher.ds's attempt trace carries one scripted failure's rendered class (`"${e}"`) for one deterministic golden line beside describe_net's own wording, so the corpus pins both renderings of the same failure once.

## Accept

One golden line added under the corpus gate, byte-pinned; no fixture changes; the matrix row re-classified CORPUS in the same landing.
