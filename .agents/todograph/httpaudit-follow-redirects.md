---
id: httpaudit-follow-redirects
description: "The fetch tier answers a 3xx as data and follows no redirect: decide the policy and its hop shape"
status: done
priority: 2
type: decision
assignee: lane-httpaudit
created_at: 2026-12-04T11:00:40.2785664Z
updated_at: 2026-12-04T17:24:20.280253933Z
done_at: 2026-12-04T17:24:20.280253933Z
---
Lane `httpaudit` (2026-12-04): a `3xx` answer is data and nothing follows it. `http_get` writes `Connection: close` and answers the caller the redirecting status with its `location` header, so a redirect chain is entirely the caller's to walk, and every hop is a fresh connect with its own configured timeout.

Ruling owed: does the fetch tier follow redirects (a hop budget, which codes, a cross-scheme `https` hop needing the tls tier, a host change, the `Location` value's relative spelling resolved against the request authority), or does it keep answering the status and stay a transport primitive? The caller-side cost today is a hand-written loop no source can express over `net_err`'s classes alone, since a redirect is not a failure.

Either way the record needs nothing new; the loop's policy constants are what the ruling sets.

Ruled (2026-12-05, the author in person): never follow redirects — permanent. http_get stays a transport primitive and a 3xx is data carrying its location header; the caller walks hops with an ordinary match on the status, which is not a failure. If a measured caller pain ever appears, an @std follow(url, budget) combinator is the additive answer; the engine never follows.