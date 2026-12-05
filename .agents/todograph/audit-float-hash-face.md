---
id: audit-float-hash-face
description: The hash face's float normalization contradicts its bit-structural rationale; a ruling on which equality hash() tracks, then doc and native follow
status: done
priority: 2
type: decision
tags: [vm, stdlib, audit]
assignee: lane-r1-auditfix
created_at: 2026-12-04T22:21:57.22472731Z
updated_at: 2026-12-04T22:34:32.2061811Z
done_at: 2026-12-04T22:34:32.2061811Z
---
Found by the 2026-12-05 fresh audit lane (r1-audit).

The DS `==` judge over floats is bit-structural everywhere: `OP_EQ_F64` compares `to_bits` (crates/ds-vm/src/vm/execute.rs, the "bit-structural equality: reflexive, total, dict-safe" arm), and the map's `word_eq` (crates/ds-vm/src/object/map.rs) says the same. The user-facing `hash` face does not: `float_hash_fn` (crates/ds-vm/src/native/scalar.rs) canonicalizes `-0.0` to `+0.0` and every NaN payload to the one canonical NaN before FNV-1a, so `hash(-0.0) == hash(+0.0)` while `-0.0 != +0.0` answers true. Collisions are legal, so the native is not broken; the contract sentence is. crates/ds-stdlib/src/ambient.ds's hash trait block claims "hash stays consistent with universal structural ==" and then justifies the normalization as "the bit-structural equality the hash contract requires" — backwards: under the bit-structural contract the normalization is unnecessary (bit-equal words already hash equal without it) and it is exactly what merges the unequal zeros; it is required only under IEEE `==`, which DS does not serve.

Ruling needed (human): does the `hash` face track the structural `==` (drop the canonicalization in `float_hash_fn`, hash the raw bits, so unequal floats never collide by construction) or keep the IEEE-flavored fold (then the ambient.ds sentence states the IEEE rationale, not the structural one)? Either answer is a doc line plus at most the one native; the map's internal `scalar_hash` already follows the structural reading and stays as is.

## Ruled (2026-12-05, machine, coordinator)

Equality stays bit-structural. The store rules record structural ==, so the hash face canonicalizing -0.0 and NaN payloads is legal bucket behavior, never a broken map: equal values hash equal, unequal values may collide. The defect is the inverted rationale sentence in ambient.ds; fix the sentence to state the canonicalization fact beside the structural equality. Doc-only landing, std-owned input changed so the artifact regen chain applies in the same commit.

## Landed (2026-12-05, lane-r1-auditfix, machine landing of the coordinator's 2026-12-05 ruling)

The doc-only branch landed. The hash trait block's rationale in `crates/ds-stdlib/src/ambient.ds` no longer claims hash mirrors structural `==`: equality stays bit-structural (the raw-word compare), hash is bucket behavior over it — equal values hash equal, unequal values may collide — and the fold native's -0.0-to-+0.0 and NaN-payload canonicalization is stated beside it as a legal collision, never the structural contract's requirement. `float_hash_fn` untouched per the ruling (legal bucket behavior). The regen chain ran in-commit in the identity's order (gen-std-identity, gen-std-blob, gen-std-dsi, gen-ambient, gen-ambient-dsi, the dsmod generators last): an ambient edit re-keys the bundle's member identity too (the bundle composes the ambient back), so `std_identity.rs`, `std.ast`, `std.dsi`, `std.dsmod` re-keyed beside the ambient's three — payload bytes unchanged, only headers and identity digests move (comments drop before every payload fold). Gates green: ds-stdlib 40 (drift gates included), ds-cli bare_ambient_artifact/build_identity_watch/package 145, ds-cli arena_face/ref_face 5.
