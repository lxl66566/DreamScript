---
id: http-chunked-native
description: "Decode chunked transfer coding in the native net tier: size lines, the terminating zero chunk, trailers dropped, the 1 MiB cap counting decoded bytes"
status: open
priority: 2
type: task
tags: [M5, net]
created_at: 2026-12-04T17:44:32.783249579Z
updated_at: 2026-12-04T17:44:32.783249579Z
---

Lands the author's 2026-12-05 ruling (card httpaudit-chunked-decode) in the native net tier: size lines, the terminating zero chunk, trailers dropped, the 1 MiB cap counting decoded body bytes alone (framing overhead free). The request stays HTTP/1.0 close-delimited. A chunked-response e2e against a local scripted server replaces the floor's refusal, and the parser keeps reading the coding before the Content-Length bound.
