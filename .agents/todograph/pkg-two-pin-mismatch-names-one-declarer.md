---
id: pkg-two-pin-mismatch-names-one-declarer
description: The same-(name, version) two-pin refusal names the first pinner and never the manifest that carried the disagreeing pin
status: done
priority: 3
type: task
tags: [M7, pkg, resolve]
assignee: lane-two-pin
created_at: 2026-12-05T22:50:00Z
updated_at: 2026-12-05T22:24:47.537545072Z
done_at: 2026-12-05T22:24:47.537545072Z
---
Found 2026-12-05 in the r3 pkg-audit lane reading the settle's pin bookkeeping.

`Settled::pins` keeps one `(Hash128, String)` per `(name, version)`, so when a second declarer pins the same pair at another hash the refusal carries the *first* pinner as `dependent` and the second declarer's hash as `found`, but not the second declarer's name: `crates/ds-pkg/src/resolve.rs:1078-1085` raises `HashMismatch { dependent: first.clone(), found: *hash, .. }` where the current declarer (`record`'s `dependent` argument) is discarded, and the rendering (`resolve.rs:296-305`) spells "`{name}` at {version}: `{dependent}` pinned content {pinned}, but {found} arrived" — "arrived" has no subject. In a graph with several packages pinning one dep, the user reads which manifest owns one side of the conflict only.

The variant is shared with the fetch-side disagreement (`fetch_row`, `resolve.rs:733-742`), where no second declarer exists (the fetched content is the `found` side), so a field naming the declarer has to be optional and the rendering has to keep the fetch wording. That is a public-enum change (`ResolveError::HashMismatch` gains a field; ds-cli matches the variant with `..` so only the constructor and the display move), hence a card rather than a driver-side patch.

Suggested shape: `HashMismatch { .., declarer: Option<String> }`, `None` at the fetch door and `Some(dependent)` at the settle door, rendered as "`{declarer}` declares {found}" beside the existing clause when present. Pin: two packages pinning one `(name, version)` at two hashes, asserting both declarers are named; `crates/ds-pkg/tests/resolve.rs`'s existing hash-pin pins keep their `matches!` shape.


Landed 2026-12-06 (machine ruling same day, lane two-pin). `HashMismatch` gained `declarer: Option<String>`: `None` at the fetch door (wording byte-identical) and `Some(dependent)` at the settle door. The settle face renders the ArtifactConflict/PathConflict two-clause shape — `{dependent}` pinned content P, `{declarer}` declared content F — naming both declarers beside the hashes they pinned; declarers are the manifests package names because the settle pin bookkeeping carries no path for registry-served declarers. Pinned by exact-message assertions over the existing two-declarer block in `crates/ds-pkg/tests/resolve.rs` (`the_taxonomy_refuses`): both declarers, both hashes, and the byte-identical fetch face. Tooling note: rustfmt format_strings joins `\`-continued literals inside deeply nested write! bodies with literal spaces (macro bodies re-clamp max_width), so the refusal renders through two short single-line `write!` calls.