---
id: http-chunked-native
description: "Decode chunked transfer coding in the native net tier: size lines, the terminating zero chunk, trailers dropped, the 1 MiB cap counting decoded bytes"
status: done
priority: 2
type: task
tags: [M5, net]
assignee: lane-r1-chunked
created_at: 2026-12-04T17:44:32.783249579Z
updated_at: 2026-12-04T20:44:39.196063138Z
done_at: 2026-12-04T20:44:39.196063138Z
---

Lands the author's 2026-12-05 ruling (card httpaudit-chunked-decode) in the native net tier: size lines, the terminating zero chunk, trailers dropped, the 1 MiB cap counting decoded body bytes alone (framing overhead free). The request stays HTTP/1.0 close-delimited. A chunked-response e2e against a local scripted server replaces the floor's refusal, and the parser keeps reading the coding before the Content-Length bound.

Landed (2026-12-05, lane-r1-chunked): the chunked coding decodes in the shared finish (`decode_chunked` in `crates/ds-vm/src/net.rs`) — hex size lines with the extensions dropped, each chunk's data closed by its CRLF, the terminating zero chunk ending the body, the trailer section dropped whole; the codings read ahead of any `Content-Length`, so the framing takes the body's extent over an announced count (the count standing down even when it cannot parse), and a coding the tier does not decode still refuses naming itself (`gzip, chunked` names `gzip`, a list the chunked coding does not end names all of them). The 1 MiB cap reads the decoded body bytes alone: a full-cap body in 16-byte chunks (raw past the cap from the framing) decodes whole, one chunk past it refuses, and an announcement past the cap refuses before its short read names the absurd count. The read loops' old 1 MiB raw refusal became `HTTP_RAW_BOUND` (8x, six raw bytes per decoded byte at the finest legal chunking) — a memory guard, never a legal framing's refusal — over the blocking exchange, the parked plain fetch, and the parked TLS fetch, all naming the one refusal (`net::over_cap`). The request side stays HTTP/1.0 close-delimited. Pinned by three unit tests (decode and undecodable codings, the framing's cuts and garbage, the cap reading decoded bytes alone plus the raw bound stopping the exchange) and the `net_io` e2e `http_get_decodes_a_chunked_response` against a local scripted server.
