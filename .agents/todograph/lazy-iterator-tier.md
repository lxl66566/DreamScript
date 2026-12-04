---
id: lazy-iterator-tier
description: "A statement-scoped lazy iterator tier over D3's fused cursor: sources, chain spelling, affine elements, effects; parked discussion"
status: open
priority: 3
type: decision
tags: [M7, fp-surface, parked]
created_at: 2026-12-04T17:51:16.239377624Z
updated_at: 2026-12-04T18:01:04.568555727Z
---
Raised by the author (2026-12-05): DS aims at a function-friendly shape; does a lazy iterator tier earn a user surface?

Survey facts. Lazy-by-default data is the minority (Haskell, Clojure's chunked seqs); the mainstream shape is eager collections plus a lazy chain tier: Rust's Iterator (lazy adapters, eager collect), Python generators, OCaml Seq, F# seq, Scala LazyList/views, Swift's lazy adapters, Java Stream. The chain tier is where functional composition stops paying intermediate allocations.

DS facts that shape the answer. D3 rules combinators over a hidden linear cursor fused into loops by the compiler, public generator syntax refused with this card owning the reopen — so part of the value may already be delivered invisibly. C2 keeps borrows call-scoped, so a chain held across statements is an escape; the DS-shaped scope is the enclosing statement (the native answer channel's borrowed reach, the ref[t] discipline) — a chain spelled and consumed inside one expression/statement needs no new escape rule. Affine elements compose (a single-pass linear cursor moves each element once) but forbid reiterating a chain. Chain lambdas' effect rows compose onto the consuming expression — an open checker question.

What a user surface would buy beyond today: uniform sources (list, range, string chars, map entries, file lines), early termination (take/first over unbounded sources), and zero intermediate allocation where D3's fusion does not already deliver it.

Open questions: the source roster; the chain's reach (statement vs expression); the collect/to_list spellings; the unbounded-source seam against D3's generator refusal; and a measurement of what D3's fusion already delivers on the kernels before any surface is designed.

Status: parked discussion. Eager lists plus compiler fusion stay until the discussion answers; a tier lands when it earns its keep — gated on the measurement and the open questions, never on a release.
