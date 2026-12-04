---
id: pkg-registry-client-policy
description: "The registry client and store leave five policy calls unmade: a failed clone's retry, the per-resolution re-clone, cache eviction, and two install edges"
status: open
priority: 2
type: decision
tags: [M7, pkg]
created_at: 2026-12-04T11:12:38.847018812Z
updated_at: 2026-12-04T11:12:38.847018812Z
---
The fetch/registry audit leaves five policy calls unmade; every other seam of `GitRegistry::fetch`/`fetch_artifact`, `Registry::fetch`/`fetch_artifact`, and the store's install answered either a landed fix or verified clean (the clean list sits below).

1. A failed clone is not memoized. `GitRegistry::ensure_snapshot` (`crates/ds-pkg/src/remote.rs`) fills the snapshot slot only on success, and a refused demand is retried only once its demand key moves, so a second *distinct* demanded name asks the client again and re-runs `git clone` under the 120s budget. An unreachable host with N demanded names therefore costs up to N budgets before the run refuses. Decide between one attempt per client (the first failure is the client's answer for its lifetime, the run still reports it once) and a bounded retry count (a transient blip heals, at the risk of multiplying the wait above).
2. The snapshot is re-cloned once per resolution. `resolve_front` (`crates/ds-cli/src/package.rs`) opens a fresh `RegistryClient` per command, and the dev watch resolves again per reload (`crates/ds-cli/src/dev.rs`), so a hot session against a git registry pays a full shallow clone on every reload. The same partial-clone seam 63-2 records (`the registry client's per-file sparse fetch needs a partial-clone-capable server`), which the reload frequency argues for.
3. The store never evicts. Installed bundles and artifacts are content-addressed with no age or count and no collector, so a cache gains a file per version ever resolved and never loses one. Decide the eviction rule (age, count, or an explicit prune verb) before a cache grows unbounded.
4. An interrupted install leaves its temp file. `Store::write_atomic` removes the temp file on every drop, so only a kill between its creation and `persist` leaves one in the segment directory; `Store::rows` skips it (its extension is not `pkg`) and `Store::load` never looks at it, so it is growth alone, never a served artifact. Decide whether a store sweep belongs beside the install.
5. A replace that collides with an open reader refuses on Windows. `NamedTempFile::persist` replaces through `MOVEFILE_REPLACE_EXISTING`, which fails with a sharing violation when another handle holds the target without `FILE_SHARE_DELETE`, so a concurrent `Store::load` turns an install into `StoreError::Io`; the provider degrades to serving without caching, so no wrong answer lands. A bounded retry on the transient kinds would close it, and a Windows host has to measure it first.

## Verified clean (audit of 2026-12-04)

- Partial or failed clone: the clone lands in a `TempDir` and a failed child (missing repository, killed past the budget) drops it with the error, so nothing half-populated survives and the next demand re-clones from scratch.
- Moved or force-pushed ref: the client clones once per client and a client lives one resolution, so the next run reads the moved rows; the store stays content-addressed, so a warm pin keeps serving after a repin.
- Cache entry disagreeing with the fetched bytes: the store answers `StoreError::Disagreement` naming the file and the provider refetches to repair; a registry row whose bytes disagree with its pin refuses hard naming both hashes and installs nothing.
- Concurrent fetches of one artifact converge: writers race to byte-identical content, and `parallel_installers_of_one_artifact_converge_on_one_file` pins the repair path too.
- A reader never sees a half-written artifact: the write is temp-file-plus-rename, so a reader sees the identity absent or whole.
- Offline behaviour: a remote nothing clones refuses in git's own words (missing path, unreachable host, absent git binary), never a taxonomy answer; the 120s budget bounds the wait and `GIT_TERMINAL_PROMPT=0` refuses a credential demand instead of parking.
- The local index door refuses a root that is not a directory, a root carrying no index segment, and a name outside the grammar; the git door answers the same grammar refusal before it clones, names the remote (never its temp snapshot) for a clone that is not a registry, and serves the artifact storage by content hash.
