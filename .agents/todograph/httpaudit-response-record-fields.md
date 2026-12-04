---
id: httpaudit-response-record-fields
description: "http_resp drops the status line's protocol version and reason phrase: decide whether the record widens"
status: open
priority: 3
type: decision
assignee: lane-httpaudit
created_at: 2026-12-04T11:00:40.307377317Z
updated_at: 2026-12-04T11:00:40.307377317Z
---
Lane `httpaudit` (2026-12-04): `http_resp` carries the status code, the header map, and the body. The status line's other two fields are dropped by `net::parse_head` — the `HTTP/1.x` protocol version (now validated, never recorded) and the reason phrase (`OK`, `Not Found`), which no caller can read back for a custom status.

Ruling owed: whether the record widens. A new field is an ambient declaration change (`crates/ds-stdlib/src/ambient.ds`), so it lands with the regenerated artifacts and a record-arity change in `net::resp_answer`'s span and every caller's lowering. The grammar's alternatives are a `version` word (`HTTP/1.0` vs `1.1` is what a caller would branch on for keep-alive) or the phrase as a fourth `string`. Nothing in the corpus asks for either today.
