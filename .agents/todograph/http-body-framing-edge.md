---
id: http-body-framing-edge
description: "Malformed body framing degrades silently: negative or unparsable Content-Length and close-delimited bodies skip the 400 and mis-frame keep-alive"
status: in_progress
priority: 2
type: task
tags: [net, std]
assignee: r16std
created_at: 2026-12-12T20:17:45.673347777Z
updated_at: 2026-12-12T20:20:55.974780036Z
---
Fresh-eyes review (lane r15-review, 2026-12-13) P2 robustness: three body-framing edges in the @std http server face all degrade silently instead of answering 400. (1) A negative Content-Length (`http_body_total` returns it, the drain loop's `have < total` is false at once) rides as "the whole rest is the body". (2) An unparsable count answers no-count, so the face treats the request as body-less. (3) A request carrying a body with neither Content-Length nor chunked (HTTP/1.0 close-delimited or simply malformed) frames an empty body, keep-alives, and then reads the body's bytes as the next request's head — the garbage head refuses and the connection ends one round late. Fix sketch: 400 a count `parse_int` refuses or that is negative, and end the connection (no keep-alive) when a request declares no framing at all and its head read carried bytes past the blank line. Pins: extend http_server_run with the three malformed-head shapes.
