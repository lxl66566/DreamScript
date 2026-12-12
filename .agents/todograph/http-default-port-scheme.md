---
id: http-default-port-scheme
description: http_get defaults an https URL without a port to port 80 and fails with a corrupt-TLS error; the scheme must own the default port
status: done
priority: 0
type: task
tags: [M5, net, bug]
assignee: lane-http
created_at: 2026-12-10T19:51:44.826503249Z
updated_at: 2026-12-10T20:05:57.361746566Z
done_at: 2026-12-10T20:05:57.361746566Z
---
## Current state
Verified P0 finding #3 in docs/reviews/2026-12-11-language-and-dx-review.md.

`http_get("https://example.com/")` fails with `received corrupt message of type InvalidContentType`; the explicit `https://example.com:443/` spelling returns 200. Root: crates/ds-vm/src/net.rs `split_target` falls back to `HTTP_PORT = 80` for every scheme.

## Next slice
Scheme-specific default ports (http 80, https 443) in split_target; regression test on the port resolution (unit test or loopback fixture; no live-internet dependency in CI).
