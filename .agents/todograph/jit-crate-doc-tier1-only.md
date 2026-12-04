---
id: jit-crate-doc-tier1-only
description: ds-jit's crate doc says the VM never calls the lowering and codegen waits on its ruling; the switch, writer, calls, traps, and tags landed
status: done
priority: 3
type: task
tags: [M8, S, docs]
assignee: lane-jitdoc
created_at: 2026-12-04T09:47:37.070144952Z
updated_at: 2026-12-04T13:35:32.339162215Z
done_at: 2026-12-04T13:35:32.339162215Z
---
## Current state

`crates/ds-jit/src/lib.rs` opens: "The VM does not call it yet — the landing is additive, and the codegen and tiering door (J-variants, loop-body OSR, stencils) waits on its own decision." The tree contradicts it: `crates/ds-vm/src/loader.rs` builds `ds_jit::lower::lower(&module)` behind `Vm::enable_tier2` (`crates/ds-vm/src/vm.rs`), `crates/ds-jit/src/word1.rs` compiles the covered subset at install (constants, arithmetic, the checked arithmetic with its trap report, branches, the tag construction and tests, plain intra-module calls), and `crates/ds-jit/tests/differential.rs` pins the tier pairs. The tiering-door ruling landed 2026-12-04 (H1.5 in `docs/en/design-decisions.md`): loop-body OSR first, copy-and-patch stencils. Loop-body OSR, the in-frame J-variant transitions, superinstructions, and the non-x86-64 stencils stay open.

## Fix

Restate the crate doc as current behavior: the load path builds the lowering on the tier switch and stores it on the installed version, `word1` compiles covered descriptors at install, and the remaining writer slices are the refs design (card word1-fiber-route), native and generic callees, callable-word mints, and tail-frame reuse (card word1-calls).

Probe: `sed -n '5,12p' crates/ds-jit/src/lib.rs` against `rg -n 'ds_jit::lower::lower|enable_tier2' crates/ds-vm/src`.

2026-12-04 (lane-jitdoc): `crates/ds-jit/src/lib.rs` now states the load path's lowering behind the tier switch, `word1` compiling the covered bodies and flipping their descriptors at the same install, the covered subset as a crate-level section, and the open surface (loop-body OSR, the in-frame J-variants, superinstructions, other-target stencils, tier 3). Residual outside this card's file: `crates/ds-vm/src/vm.rs`'s `enable_tier2` doc and `crates/ds-vm/src/lib.rs`'s entry paragraph still say no tier-2 code exists and the word-1 flip is uncalled; they belong to the ds-vm lane. The crate doc's pre-existing `[`SlotType`]` link resolves to nothing, since the crate re-exports no `SlotType`.
