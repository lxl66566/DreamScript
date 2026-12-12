---
id: fn-typed-param-signatures
description: A fn-typed parameter accepts only bare idents; a spelled signature like fn(http_req, map[string,string]) -> http_resp refuses at parse
status: done
priority: 2
type: task
tags: [parse, front-end, language]
assignee: lane-fnparam
created_at: 2026-12-11T22:03:56.157540921Z
updated_at: 2026-12-12T05:21:12.077698946Z
done_at: 2026-12-12T05:21:12.077698946Z
---
Found by lane-httproute (2026-12-12, recorded on http-server-surface): the router wanted a handler parameter typed fn(http_req, map[string,string]) -> http_resp and the parse refused, so the request-borne params route around the gap. Repro first on current main; scope: the fn-type grammar's parameter positions — whether member-typed signature spellings should parse beside bare idents, and what the checker/lower already support behind the grammar. Smallest honest slice or a spanned diagnostic naming the boundary.
Ruling (machine-made, 2026-12-12, lane fnparam): spelled signatures admitted — a fn type's parameter slots accept the full type spelling, `fn(http_req, map[string,string]) -> http_resp` parsing and checking in every fn-type position (parameter annotation, field, alias, return annotation, generic bound, case payload, expression-position ctor parens). The bare-ident-only refusal was an artifact of the fn_type rule sharing the fn item's parameter rule, never a ruling, and the suspected parse ambiguity does not exist: a fn item's parameter parens follow `ident generics?` while a fn type's follow the `fn` keyword itself. Kept boundary: a bare single-segment ident slot keeps its named reading (the in-scope variable reading, `impl[t] list[fn() -> t]` resting on it), a spelled slot carries its type with an empty name, and returning a fn-typed parameter word keeps the standing DS4009 M3 refusal (pre-existing face, outside this card). Landed as `feat(ds-parse): fn-type slots take spelled signature types`, pinned by the parse slot-shape tests, the ds-fmt fixtures, and the ds-lower router-shape e2e.