---
id: rev-substitute-sentinel-span
description: A substituted-type refusal cites the std/ambient.ds:1:1 sentinel span instead of the user's call site (zip/enumerate over a union element)
status: done
priority: 3
type: task
tags: [diagnostics, lowering]
created_at: 2026-12-01T13:34:52.598860344Z
updated_at: 2026-12-01T21:00:00.774768176Z
done_at: 2026-12-01T21:00:00.774768176Z
---
Found while landing B15 (lane J, 2026-12-01): `Types::substitute`'s refusal `unsubstituted()` (crates/ds-lower/src/types.rs) mints `Span::new(FileId::new(0), 0, 0)` = `std/ambient.ds:1:1`, so a user's `xs.zip(ys)`/`xs.enumerate()` over `list[int | none]` refuses DS4009 "a substituted type ... tuple element's solved type is a union" at the sentinel rather than at the call. The callers already holding a site span: func/member.rs (member instance body), func/instance.rs, func/plan.rs (two sites). Next slice: thread the real site span into `Types::substitute`/`unsubstituted` (an explicit site parameter, not an implicit default) and pin that the refusal names the user's call site; audit the remaining sentinel spans in ds-lower/ds-check the same way.Landed (a91f83ff, 2026-12-01): the substituted-type refusal re-spans to the asking call site; pinned by crates/ds-stdlib/tests/union_element_refusal.rs.