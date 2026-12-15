---
id: corpus-http-server-lifecycle
description: "A corpus slice for the @std http server face and chan close: the router's pure surface and the close drain never answer under the corpus gate"
status: done
priority: 2
type: task
tags: [conformance, corpus, std, net]
assignee: r16corp
created_at: 2026-12-12T21:11:47.971624214Z
updated_at: 2026-12-12T21:34:05.993769767Z
done_at: 2026-12-12T21:34:05.993769767Z
---
# corpus-http-server-lifecycle

## Current state

The @std http face — server (4429e323), router (80875671), request framing and chunked decode (e1fd4b9a), the r16 cap/framing refusals (c7d25075, 7bc4dcd7, 4059b874, dd64f9c3, d23b8203) — is pinned solely by fixtures/http_server.ds plus crates/ds-cli/tests/http_server_run.rs's real-TCP suite; the corpus gate never runs any of it (`serve(`/`router(`/`http_req` have zero conformance hits; real_rest_fetcher.ds deliberately scripts the transport client-side at :20-24). The chan close face (67034863) the lifecycle depends on is fixture-only too: 67034863 only adapted chan_surface.ds's recv match to the new `held | none` answer (:26-33), the `none` arm is dead there, the file never calls close, and `.close()` has zero conformance hits — the honest shutdown shape runs only in fixtures/http_pool_stop.ds.

## Next slice

Two corpus items, both deterministic under `ds run`, no fixture additions.

1. chan_surface.ds gains a close-and-drain run item: a buffered channel holding a deinit-carrying payload, `close()`, recv serving the buffered element with its claim firing at the received binding's death, a second recv answering none, a second close proving idempotent; one reject item staging a send landed after the close. This pins the close face's corpus slice without any socket and gives the payloaded channel file its drain door.

2. A new real_* program (working name real_url_router.ds) over the face's pure surface — the router's logic lives there, and the socket-framing facts stay with the fixture suite per the corpus's scripted-transport convention.

## Program sketch

```
fn hello(req: http_req) -> http_resp { http_resp { status: 200, headers: map[string, string](), body: "hello" } }
fn echo(req: http_req) -> http_resp { ... req.params.get("word") ... }

const routes = [
  http_route { method: "GET", pattern: "/hello", handler: hello },
  http_route { method: "GET", pattern: "/w/:word", handler: echo },
]
const route = router(routes)
// requests constructed in source: method, target (query included), headers, body, params
const hit = route(http_req { method: "GET", target: "/w/alfa?x=1", headers: map(), body: utf8_encode(""), params: map() })
const wrong = route(http_req { method: "POST", target: "/hello", ... })   // the 405
const miss = route(http_req { method: "GET", target: "/nope", ... })      // the 404
println("${hit.status} ${hit.body} ${wrong.status} ${miss.status}")
println(percent_decode("a%20b"))          // pub, http.ds:117
println(status_text(404))                 // pub, http.ds:76
```

Every printed fact is deterministic: route match, the query split off the target, `:word` capture percent-decoded, the wrong-method and miss statuses, the decode and the status text. The bytes body rides utf8_encode; no listener is opened. Accept: two new corpus run items with pinned goldens — the http face's deterministic core and the chan close drain both answer under the corpus gate.


## Landed (2026-12-13, lane r16-corpus, 8cda88cd, base 363008f3)

chan_surface.ds carries the close-and-drain run item (buffered element serving past close with its claim firing at the frame death, the none miss, the idempotent second close, closed true) and the send-after-close as a declared-but-uncalled trap item — staged `run` with the shift_bitwise trap-item note, not `reject`: closedness is runtime state, the checker fires no diagnostic on a send after close, so a reject staging would claim a refusal that never checks. real_url_router.ds joins the corpus: router() dispatch over constructed requests, the :word capture percent-decoded with the query split off the target, 405 and 404 faces, percent_decode and status_text beside, no listener. Goldens: chan row extended in place; the router row pins 200 word alfa 405 404 / decoded word a b / a b / Not Found / OK.