---
id: http-server-surface
description: "No HTTP server surface: only raw TCP and a client http_get; method, headers, body upload, keep-alive, chunked responses, and routing are all user code"
status: in_progress
priority: 1
type: task
tags: [net, std]
assignee: lane-httpd
created_at: 2026-12-10T20:31:58.068641797Z
updated_at: 2026-12-10T22:10:52.024428098Z
---
Review finding #13 (docs + lane: a 49-line hand-rolled HTTP/1.1 server answers real curl; the reference carries only `http_get`, request is HTTP/1.0 GET). The review's own priorities name HTTP server and client request control as P1 library work. Related cards: http-std-home rules the client's @std ds-source home; http-chunked-native and the httpaudit cards are client-side. This card owns the server face: request parsing, method/header/body control, response writing with keep-alive and chunked shapes, and a routing surface. P1 per the intake triage.
