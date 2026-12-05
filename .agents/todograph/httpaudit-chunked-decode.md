---
id: httpaudit-chunked-decode
description: "The fetch tier decodes no transfer coding, so a chunked answer refuses at the floor: decide whether to decode it"
status: done
priority: 2
type: decision
assignee: lane-httpaudit
created_at: 2026-12-04T11:00:40.293441236Z
updated_at: 2026-12-05T15:40:00Z
done_at: 2026-12-04T17:43:20.868419549Z
---
Lane `httpaudit` (2026-12-04): the 2026-11-30 net-face ruling keeps the request HTTP/1.0 close-delimited and the tier decoding no transfer coding. A peer that answers `Transfer-Encoding: chunked` (every HTTP/1.1 server that streams, and the default shape of most proxies) therefore answers `net_err` at the family floor (`undecoded transfer coding chunked`) instead of handing its chunk framing out as body text; the parser refuses the coding before the `Content-Length` bound.

Ruling owed: whether the tier decodes the `chunked` coding (sizes, the terminating zero chunk, trailers folded into the header map or dropped), and what a chunked body means for the 1 MiB cap (the framing overhead counts against it today). Decoding also reopens the `Content-Length` interplay: RFC 9112 lets the declared length stand while the payload is coded, so the parser must read the coding first, which it does.

Ruled (2026-12-05, the author in person): decode it, natively now — the tier stays native and the chunked coding decodes in the net tier (size lines, the terminating zero chunk), trailers dropped, the 1 MiB cap counting decoded body bytes alone (framing overhead free). The request stays HTTP/1.0 close-delimited. The @std migration is recorded as a parked feasibility round (card http-std-home): complexity and performance measured there, native staying if the overhead measures too large.

Doc home reseated (2026-12-05, the stdlib fresh-eyes audit): the decode landed with the ambient's `http_resp` body run still claiming a close-delimited body. The field run and the face's own comment now state the decode order — a chunked coding loses its framing (size lines' extensions and the trailer section dropped), else a Content-Length truncates, else the body ends at the peer's close — and `reference.md` is re-dumped.
