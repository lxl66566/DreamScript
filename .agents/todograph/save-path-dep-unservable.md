---
id: save-path-dep-unservable
description: "`ds save` installs a path-dep bundle every consumer refuses; decide the conversion point and whether save rewrites the manifest"
status: done
priority: 1
type: decision
tags: [M7, package, cli]
created_at: 2026-12-04T09:40:50.278696633Z
updated_at: 2026-12-04T20:57:58.669174236Z
done_at: 2026-12-04T20:57:58.669174236Z
---
`ds save` installs a bundle whose manifest declares a `[deps.<name>] path` row. The store serves bundles, and resolution refuses a store-served package that declares a path dep, so the installed artifact is unservable by construction: no consumer that pins the identity `ds save` printed can link it.

Reproduced at HEAD over a fresh binary (`$DS_CACHE` private): a package root with the rows below saves clean, and a consumer pinning the installed identity then refuses.

```
# p/ds.pkg
name = "p"
version = "0.1.0"

[deps.foo]
path = "../foo"
```
`ds save /tmp/probe/p` exits 0 and prints `saved p 0.1.0 as blake3:049335cd...`. A consumer pinning that identity (`p = { ver = "0.1.0", hash = "blake3:049335cd..." }`) refuses at the run:

```
`p` was served from the store and declares the path dep `foo`; a fetched bundle carries no directory to resolve a path against — declare the dep in the root manifest, or repin `p` when publishing
```

The design record (`docs/en/design-decisions.md`, package stack) says a store- or registry-served package declaring a path dep refuses and that "publishing converts path deps to pins", so the end state is a pinned row, not a path row. What is unruled is where the conversion happens and whether it rewrites the user's manifest.

Three options:
- Convert inside `ds save`: resolve the linked directory, read the dep's own manifest for its version and the bundle identity the store/cache computes, rewrite the row inline, and install the pinned manifest. Save then mutates the tree it was pointed at, and a `ds link` row disappears on a verb whose contract is otherwise read-only over the tree.
- Refuse inside `ds save`, naming the conversion: the invalid state never reaches the store, and the user runs `ds save` on the dep and edits the row. Costs a reseat of `crates/ds-cli/tests/scaffold.rs::link_writes_the_row_and_the_graph_picks_it_up`, which deliberately pins the current compile-and-install behavior; the conservative interim if the author wants the invalid state unrepresentable before a conversion point lands.
- Move the conversion to a publish/push step of its own and keep `ds save` local-only: today no such verb exists, so a locally linked package can still be installed and then never consumed.

Until one lands, the current behavior stands and is pinned.
## Investigated (2026-12-05, lane-r1-sweep)

**Ground truth.** `save` (crates/ds-cli/src/save.rs:58) reads the manifest and never rewrites `deps`; the verb's only manifest write is the script-mode generation (save.rs:140), whose rows are only the reserved `@std` pin. The save-time compile gate (`compile_for_save`, crates/ds-cli/src/package.rs:654) resolves the path dep against the live tree, which is why save exits 0, and the installed bundle keeps the `[deps.<name>] path` row; the consumer-side refusal is `ResolveError::OrphanPath`, raised in the settled pass at crates/ds-pkg/src/resolve.rs:1108-1117 and rendered at :364. No publish verb exists (the sibling card `crates-publish-policy` records the same hole from the release side), so the design record's "publishing converts path deps to pins" has no owner today.

**Options.**
1. Convert inside save: save the dep's own bundle first, then rewrite the row to a pin. The printed identity becomes servable, but save turns into a transitive install that mutates the tree it was pointed at — a verb otherwise read-only over the tree gains a write side effect.
2. Refuse inside save, naming the conversion: a manifest carrying any `DepBound::Path` row refuses right after `read_manifest`. The store keeps its invariant (everything installed is servable), the user's escape is mechanical (`ds save` the dep, then edit the row to the printed pin), and conversion ownership stays where the design record already places it — the future publish verb.
3. Conversion at a publish verb of its own, save stays local-only: the endgame shape, but the verb does not exist, so the hole stays open until it lands.

**Recommendation.** Option 2: it makes the unservable artifact unrepresentable at the boundary instead of unrepresentable in the store, and keeps save's contract read-only over the tree while leaving conversion with the publish verb the design record already names. Cost to land: one dep scan plus a bail in crates/ds-cli/src/save.rs (after it, `compile_for_save` never sees a path row, so package.rs needs no change), a reseat of crates/ds-cli/tests/scaffold.rs:276 (`link_writes_the_row_and_the_graph_picks_it_up`, which pins the current link-then-save flow), and a refusal test; ds-pkg untouched.

## Ruled (2026-12-05, machine, coordinator)

ds save refuses a manifest carrying any path dep row, naming the publish verb as the conversion point. Save stays read-only and the store's servability invariant keeps one owner. Revisit only when the publish verb exists.