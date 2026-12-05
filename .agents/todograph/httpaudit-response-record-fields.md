---
id: httpaudit-response-record-fields
description: "http_resp drops the status line's protocol version and reason phrase: decide whether the record widens"
status: done
priority: 3
type: decision
assignee: lane-httpaudit
created_at: 2026-12-04T11:00:40.307377317Z
updated_at: 2026-12-04T21:16:37.353452703Z
done_at: 2026-12-04T21:16:37.353452703Z
---
Lane `httpaudit` (2026-12-04): `http_resp` carries the status code, the header map, and the body. The status line's other two fields are dropped by `net::parse_head` — the `HTTP/1.x` protocol version (now validated, never recorded) and the reason phrase (`OK`, `Not Found`), which no caller can read back for a custom status.

Ruling owed: whether the record widens. A new field is an ambient declaration change (`crates/ds-stdlib/src/ambient.ds`), so it lands with the regenerated artifacts and a record-arity change in `net::resp_answer`'s span and every caller's lowering. The grammar's alternatives are a `version` word (`HTTP/1.0` vs `1.1` is what a caller would branch on for keep-alive) or the phrase as a fourth `string`. Nothing in the corpus asks for either today.

## Investigated (2026-12-05, lane-r1-sweep2)

Ground truth. `parse_head` (`crates/ds-vm/src/net.rs:960`) validates the `HTTP/1.x` token via `is_http_version` (net.rs:994) and drops it; the reason phrase is never read (`split_whitespace` consumes version and code, the rest discarded). `HttpResponse` (net.rs:724) carries status, headers, body; `resp_answer` (net.rs:1005) frames the three-field record under `PLATFORM_IO_OK`, and every caller routes through it (net.rs:1464, `crates/ds-vm/src/tls.rs:114` and 153, `crates/ds-vm/src/vm/wait.rs:223`, 770, 797), so the arity change is one seam beside the ambient declaration. `http_resp` (`crates/ds-stdlib/src/ambient.ds:1755`) declares the three fields, and an ambient edit re-keys the embedded pre-lowered artifact (`crates/ds-cli/src/ambient_dsmod.rs`). The fetch is HTTP/1.0 close-delimited (ambient.ds:1750, net.rs:863), so the minor version a caller would branch on is constant, and the phrase is the protocol's demoted display text.

Options. (a) Keep the record closed (status, headers, body). (b) Add a `version` field — the keep-alive branch. (c) Add the reason phrase as a fourth string.

Recommendation. (a) — this tier refuses any non-HTTP/1.x answer and is close-delimited, so a version field names a distinction no caller can act on, and the phrase is non-normative text a record field would promise permanently; widening later is additive (a fourth payload value in `resp_answer` beside the ambient field), so the deferral costs nothing structurally. Trigger: a measured caller need (a keep-alive tier, or a custom-status consumer). Landing if it fires: `crates/ds-vm/src/net.rs` (`parse_head`, `HttpResponse`, `resp_answer`), `crates/ds-stdlib/src/ambient.ds` plus the regenerated ambient artifact.

## Ruled (2026-12-05, machine, coordinator)

http_resp stays closed at three fields: the tier refuses any non-HTTP/1.x answer and is close-delimited, so a version field names a branch no caller can act on and the reason phrase is protocol-demoted text. The trigger to reopen is a keep-alive tier or a custom-status consumer; widening later is additive through the one resp_answer seam.