---
id: link-probe-round-r1
description: "The 2026-12-08 link-layer probe round: 8 families, 10 findings carded, clean ledger per family, probes kept under probes/lane-linkprobe"
status: done
priority: 2
type: task
tags: [audit, diag]
assignee: lane-linkprobe
created_at: 2026-12-07T22:03:12.16133115Z
updated_at: 2026-12-09T19:58:00.978620746Z
done_at: 2026-12-09T19:58:00.978620746Z
---
Current state: the 2026-12-08 link-layer probe round (lane-linkprobe, worktree r1-docs at main 8f949c1c, ds built in the worktree target, probes over a private DS_CACHE=/tmp/linkprobe-cache). Eight families probed with two-package probes under probes/lane-linkprobe/ (uncommitted, kept for inspection). Findings carry the link tag; each card holds its minimal repro. Clean verdicts below so future lanes do not re-probe.

Findings (all created 2026-12-08):
- link-bare-case-labels (p2): bare case spellings over a linked enum refuse at the consumer; qualified crosses; bare unit arms resolve — inconsistent.
- link-trait-param-dispatch-ds4009 (p2): trait-typed-param body lowers DS4009 with 2+ instances, checker accepts, uncalled body kills the package.
- link-trait-param-single-impl-ds2014 (p3): one-instance variant refuses DS2014 bogus `show`/`shows` ambiguity.
- link-ds2052-span-producer-file (p3): DS2052/DS2047 primary spans land in the producer's file.
- link-third-party-trait-rows-unserved (p2): mid-package trait impls neither serve dependents (DS2013) nor conflict (DS2048 unreachable for trait rows).
- link-ds2047-duplicate-warning (p3): DS2047 emitted twice byte-identical.
- link-error-alias-cross-package (p2): package alias over the ambient failure taxonomy refuses DS4021; tutorial idiom unservable.
- link-deinit-container-doors-ds4009 (p2): linked deinit values refuse DS4009 at channel/box/capture doors; checker accepts.
- link-resolution-refusal-plain-text (p3): missing-dep and DS4005 cycle refusals render without codes.
- link-cascade-diagnostics (p3): per-use DS2004+DS2002 floods after import-row refusals.

Clean ledger (do not re-probe these green):
- Producer tags/enums: payloaded-struct-case enums bind; qualified case spellings (pattern, construction, value) cross; exhaustiveness DS2003 names linked members; .err/? extraction over linked unions runs; a3-tagmatch-adv.
- Recursive enums need a container word: direct self-nesting refuses DS2059 in the producer with the right span; box[t] is outside the link vocabulary (DS4021) while list[t] binds; DS2041 is the tag-form gate only, enum positional payloads legal.
- Producer-side illegal declarations land once, in the producer's file; the consumer never floods.
- Trait crossing: owner rows, root-over-deps rows, consumer impls of linked traits over local heads, foreign-head (int) impls, UFCS dispatch, default bodies — all green (b1); supertrait obligations refuse DS2013 at the consumer's impl door naming super+head, shadowed rows cascade to the by-design call-site DS2013 (b3b); DS2060 cycle refuses in the producer (b4).
- Inherent crossing: static (gauge.make) and value call sites green; DS2052 shadow warning semantically stable across the warm replay (root wins, identical warning reprinted, c2 run twice).
- Layering: re-export folding (facade pub import alone dispatching the origin's impl) green (d1); DS2049 internal-exercise error fires once at the producer's row (d3); DS2048's landed gate is inherent-only (see finding).
- Ambient reservations: pub import @std refuses DS4020 both forms (e1/e1b); import @std/<unknown> refuses DS4019 (e4, cascade aside); json.default() + #[derive(from_json, to_json)] + parse_json round trip green at a package root through the linked driver (e2).
- Manifest: canonical dep-row order enforced DS4014 (sorted by name); missing dep refuses naming the fill; transitive re-key over 2 hops correct with a warm DS_CACHE (edit chain_c, warm run answers the new value); producer-diagnostic replay lands in the producer's file and the fix replays green (g2); cross-package cycle refuses (g3).
- Deinit: construction + scope-death hook crossing fires exactly once at the consumer for both construction sites (f1 trimmed).
- Artifact walk: ds build over a package root writes one dsmod (deps folded); ds run against the bare artifact answers identical output; ds save → store pin (ver+hash, no path) fills a consumer's run green (h1/h2).

Not probed this round (left for a later lane): $DS_REGISTRY git-remote fills, conditional import rows (os/arch), pub(pkg) visibility crossing, named impl selections (`as compact`) crossing, generic impl heads crossing (ImplFact carries no row today).
