---
id: httpaudit-response-parser-audit
description: "Lane httpaudit: the http_get response parser audited over loopback fixtures; verdicts and landed fixes recorded"
status: done
priority: 2
type: task
assignee: lane-httpaudit
created_at: 2026-12-04T11:00:47.663999683Z
updated_at: 2026-12-04T11:01:06.821905687Z
done_at: 2026-12-04T11:01:06.821905687Z
---
Lane `httpaudit` (2026-12-04): fresh audit of the `http_get` response parser (`crates/ds-vm/src/net.rs`'s `parse_response`/`parse_head`) and the plain-fetch path (`plain_fetch`, `parked_plain_fetch`, `exchange`, `Connections::fetch_wake`), read against the loopback fixtures and re-verified through loopback sockets only. This card is the record of the clean surface and of the verdicts; do not redo the readings without a change in the audited sites.

Audit verdicts (item: state, after this round):

- Status line protocol version: was parsed by position alone, so any answer whose second whitespace token was numeric (`HELLO 200 OK`) parsed as a status. Now `is_http_version` requires an `HTTP/1.x` version token and an unrecognized line refuses with the line quoted. The version is validated, not recorded (card `httpaudit-response-record-fields`).
- Status line reason phrase: dropped, unrepresentable in `http_resp` (same card).
- Status line code: `(100..600)` gate stands; a `1xx`-only answer no longer parses as a final one.
- Header folding: an obs-fold continuation line carries no field name and refuses as `malformed response: header line ...`, which RFC 9110 permits for a client; pinned.
- Header case-insensitivity: names lowercased at parse, `Content-Length`/`Transfer-Encoding` lookups compare lowercased; pinned by an uppercased fixture.
- Duplicate `Content-Length`: was last-row-wins, so rows disagreeing on the extent answered silently. Now every row must agree (`conflicting Content-Length N and M`), identical duplicates collapse.
- `Content-Length` vs `Transfer-Encoding: chunked`: the coding was ignored entirely, so a chunked body reached the caller as its chunk framing. Now a coding other than `identity` refuses at the `net_other` floor before the length bound (decode: card `httpaudit-chunked-decode`).
- Body shorter than announced: refuses `UnexpectedEof` (landed by lane `osaudit`, `a_truncated_body_refuses_its_short_read`).
- Body longer than announced: the tail is the connection's next message and is dropped, as documented; no desync signal exists at this tier.
- Header size caps: the 1 MiB `NET_CAP` covers the whole response including the header section, and the terminator scan is linear in the received bytes with no per-head rescan, so a header bomb costs the same one cap — no separate header cap is owed.
- Non-HTTP answer: a text greeting now refuses the version check; a TLS alert record answering a plaintext request has no header terminator and refuses there. Both pinned.
- Interim `1xx`: was parsed as the final answer, so the successor response's head landed in the body. Now an interim answer is skipped and the parse restarts past it; a lone interim refuses (no final terminator), and a `101` refuses since the request asks for no upgrade.
- `3xx`: answered as data, never followed (card `httpaudit-follow-redirects`).
- The `http_resp | net_err` record: status word, header map (a repeated name keeping its last value), body `Ref` — three words under the ok discriminant, a non-2xx status carried as data; pinned by `the_answer_spans_the_response_record`.

Residuals no card owns: the parked and blocking drains both read to the peer's close, so a `Connection: keep-alive` peer that never closes rides the configured timeout instead of answering at the announced length; and the failure-class floor renders the coding in the message only.
