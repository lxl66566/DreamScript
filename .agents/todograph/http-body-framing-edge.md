---
id: http-body-framing-edge
description: "Malformed body framing degrades silently: negative or unparsable Content-Length and close-delimited bodies skip the 400 and mis-frame keep-alive"
status: done
priority: 2
type: task
tags: [net, std]
assignee: r16std
created_at: 2026-12-12T20:17:45.673347777Z
updated_at: 2026-12-12T20:41:45.607501209Z
done_at: 2026-12-12T20:41:45.607501209Z
---
Fresh-eyes review (lane r15-review, 2026-12-13) P2 robustness: three body-framing edges in the @std http server face all degrade silently instead of answering 400. (1) A negative Content-Length (`http_body_total` returns it, the drain loop's `have < total` is false at once) rides as "the whole rest is the body". (2) An unparsable count answers no-count, so the face treats the request as body-less. (3) A request carrying a body with neither Content-Length nor chunked (HTTP/1.0 close-delimited or simply malformed) frames an empty body, keep-alives, and then reads the body's bytes as the next request's head — the garbage head refuses and the connection ends one round late. Fix sketch: 400 a count `parse_int` refuses or that is negative, and end the connection (no keep-alive) when a request declares no framing at all and its head read carried bytes past the blank line. Pins: extend http_server_run with the three malformed-head shapes.

Landed (2026-12-13, lane r16-stdfix, machine ruling): all three edges answer the 400 with the connection ended behind it (the http_refuse helper, the 413 refusal's write-then-close shape — keep-alive would mis-frame whatever rode past, so no answer keeps the stream open). The negative count and the unparsable count both route through the refusal before any body framing; the no-framing carry (rest.len() > 0 with neither Content-Length nor chunked) refuses there, and a request declaring no framing with no carry bytes stays body-less keep-alive (every plain GET). The nginx-honest convention (a body without CL/TE on keep-alive is a bad request) rode in preference to a silent empty-body frame. Pins: the three 400 shapes beside the framing pins. Note: a declared count overshooting into pipelined bytes still rides whole into the handler's body — that carry is the deferred later face, untouched here.