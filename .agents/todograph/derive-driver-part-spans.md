---
id: derive-driver-part-spans
description: The json pair's and `default`'s part dispatches report a missing member at a minted slice of the declaration, not at the part's own extent
status: done
priority: 2
type: task
tags: [derive, diagnostics, span]
assignee: lane-derive-spans
created_at: 2026-12-05T23:10:00Z
updated_at: 2026-12-05T21:56:14.177545371Z
done_at: 2026-12-05T21:56:14.177545371Z
---
Found 2026-12-05 (lane r5-metaudit) while landing the four trait families' part-span fix: the same class remains in the driver pair and `default`. Probe on the real check:

```
struct plain { v: int }
#[derive(from_json)] struct holder { keep: plain }
```
answers `DS2004 type \`plain\` carries no member \`from_json\`` whose primary label is the blank byte between the attribute and `struct` (offset 58 in the two-line source); `to_json` names another blank; `#[derive(default)]` names the `e` of `derive` (`default.rs` probe). The trait families now present at the part's own written bytes (`crates/ds-meta/src/derive/mint.rs:799` `presenting_span`, used by `show`/`ord`/`hash`/`clone`), so the driver pair and `default` are the residue.

Sites minting the dispatch span: `crates/ds-meta/src/derive/codec.rs:604` (`type_keyed_encode`), `codec.rs:1204` (`type_keyed_decode`), `default.rs:782` (`applied_default`), `default.rs:808` (`type_keyed_call`), and the collection rows through `mint.rs:730` (`member_call`, `dec_member`/`dec_array`/`dec_object`/`set`/`push`/`len`/`get` probes). The walk already carries the part's `span` for its refusals (`encode_part`/`route_read`/`list_read`/`case_decode_arm` arguments), so the presenting byte is available at every dispatch; it must be claimed through the per-item `Mint` skip list like the trait families do, or two families over one item hand out the same byte. Whole-shape probes (`dec_object`/`dec_array`/`dec_string` over the receiver, `enc_object`/`enc_array` over the seed) have no single part: present them at the enclosing part or the receiver's own written type, whichever the ruling picks. Pin the same shape as `crates/ds-meta/tests/derive_part_spans.rs` (one declaration per family, the missing member's label inside the field's/payload's extent).

Landed 2026-12-06 (lane derive-spans): the driver pair and `default` present a missing member at the part's own extent. The type-keyed dispatches (codec.rs `type_keyed_encode`/`type_keyed_decode`, default.rs `type_keyed_call`/`applied_default`) carry the member-name identifier at `presenting_span`'s claimed byte — the checker's type-keyed refusal labels that identifier — and the per-part collection rows (`dec_member`, `set`, `push`, `len`, `get`, the list `dec_array`) present through the new `member_call_at` at the threaded part extent, every claim joining the per-item Mint skip list so two families over one item never hand out the same byte. Whole-shape probes (the receiver `dec_object`/`dec_array`/`dec_string` chain, the seed `enc_*` rows) keep minted spans per the trait families' precedent (hash's case-index fold); the delegations keep minted spans too, calling the expansion's own member. derive_part_spans.rs pins the driver pair and default beside the trait families (one declaration per family; six DS2004 labels inside the field's/payload's extent), and the todo probe's label moved from the minted attribute-area byte (offset 58) into the field's own bytes (offset 62, over `keep`). ds-meta's 22 tests and ds-lower's derive and default suites pass.