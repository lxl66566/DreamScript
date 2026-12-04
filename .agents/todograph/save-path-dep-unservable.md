---
id: save-path-dep-unservable
description: "`ds save` installs a path-dep bundle every consumer refuses; decide the conversion point and whether save rewrites the manifest"
status: open
priority: 1
type: decision
tags: [M7, package, cli]
created_at: 2026-12-04T09:40:50.278696633Z
updated_at: 2026-12-04T09:40:50.278696633Z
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
