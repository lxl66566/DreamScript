---
id: dep-row-identity
description: "Dep rows carry the transitive bundle identity: re-key dep caches, the list writer, cache validation, and watcher hot-swap (ruled 2026-11-28)"
status: done
priority: 2
type: task
created_at: 2026-11-28T00:43:13.374625805Z
updated_at: 2026-11-28T11:17:30.807496527Z
done_at: 2026-11-28T11:17:26.361026835Z
---
Ruled 2026-11-28 by the author: option A — dep rows for non-@std deps carry the transitive bundle identity (the manifest hash's own principle, identity flows transitively), so a transitive-only repin re-keys the bare walk's demand and the walk refuses loudly instead of serving the first-compiled world silently.

Landed 2026-11-28 (lane/lanedep): `identities_of` records a non-`@std` dep's bundle content hash and keeps the reserved `@std` row's ambient member identity; the three cache fold domains bumped (`ds-run-cache-v3`, `ds-dep-cache-v3`, `ds-dep-shared-v2`); `lookup_dep`'s header check pins the demand's own bundle identity; the dev watcher's hot-swap reads the same identities, so a transitive repin swaps the dependent rebuilt against its new world. Tests: `a_transitive_only_repin_keeps_the_bare_walks_worlds_apart` (both worlds kept apart, the uncompiled world refuses naming the fill), beside the flipped row pins and the unchanged warm/direct-repin legs. The checked-in ambient dsmod regenerated with the build identity's move.