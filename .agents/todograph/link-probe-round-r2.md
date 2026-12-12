---
id: link-probe-round-r2
description: "The r2 link-layer probe round over the families r1 left unprobed: registry fills, conditional rows, pub(pkg), named impls, generic heads"
status: done
priority: 2
type: task
tags: [audit, diag, link]
assignee: lane-linkprobe2
created_at: 2026-12-09T19:59:04.323112082Z
updated_at: 2026-12-09T20:09:34.406916498Z
done_at: 2026-12-09T20:08:59.905265504Z
---
scope: the five families r1 left unprobed (DS_REGISTRY git-remote fills, conditional import rows os/arch, pub(pkg) visibility crossing, named impl selections as compact crossing, generic impl heads crossing); probes committed under probes/lane-linkprobe2/; private DS_CACHE=/tmp/linkprobe2-cache; ledger recorded in this card body when done; machine-made, 2026-12-10.
## Ledger (2026-12-10, machine-made, lane-linkprobe2, worktree lane/linkprobe2, ds built in the worktree target, probes committed at 6da0e35a under probes/lane-linkprobe2/ over a private DS_CACHE)

Clean verdicts (do not re-probe these green):

- $DS_REGISTRY git-remote fills: the `file://` snapshot clone fills a cold store (verified bundle installs under `pkg/<hash>.pkg`, run answers over the fetched graph), the local index answers identically (control, also pinned by ds-cli's a_registry_index_fills_a_cold_store_run), warm replay answers from the installed store. The git client serves the committed HEAD snapshot — a working-tree row edit without a commit serves the stale row; publishing a row means committing it (probe note, not a finding). Refusal shapes all named: no `$DS_REGISTRY` gives the demand plus the `ds save`/`$DS_REGISTRY` hint; a remote with no `index` segment refuses naming the URL; an unreachable remote refuses with git's own words; an unoffered version names the highest offered; an unknown name is the provider taxonomy; a manifest pin disagreeing with the row's served content refuses naming both hashes.
- Conditional import rows: true `os`/`arch` rows select per host and bind; a false row leaves the import out so hard that a selection naming a member the producer does not even have stays silent on that host; warm replay replays identically; an unknown key (`flavor`) and a non-lowercase word (`"Linux"`) both refuse DS4024 naming the offending token.
- pub(pkg) visibility crossing: the `pub(pkg)` member never enters the interface — the consumer's plain selection refuses DS4018 with both spans (consumer selection + producer declaration); a `pub import` re-export of the same name hits the same DS4018 (over-reach through the re-export door included); `pub(pkg)` on an import row refuses DS4020; the `pub` neighbor answers across the link.
- Named impl selections (`as compact`) crossing: the named row crosses with its name — the plain call answers the unnamed impl, `as compact` answers the named instance, warm replay replays both; a selection naming no serving impl refuses DS2051 whose note lists the crossed vocabulary.
- Generic impl heads crossing: current behavior verified, the crossing itself unreachable by design — the consumer's selection of the bodiless generic `wrap[t]` refuses DS4021 (cross-package type layout/tag rows are artifact-round link facts) before any impl question arises; the impl-fact walk skips generic impls (ImplFact carries no row, consistent with r1's note); a generic struct with a variable-typed field is not declarable at all (DS2001, the field does not solve). The reachable generic story is green: a consumer's own generic impl over a local part-less head against a linked trait runs. No card — DS4021 is the designed unbindable-shape refusal, not a gap.

Finding (one new card, link-bareless-struct-impl-ds4009, p2, open): an impl over a brace-less bodiless struct checks clean everywhere and refuses DS4009 at lowering, the producer's own run included; the brace-less form seeds tag tables but carries no value layout while the checker still admits construction and dispatch over it. Adjacent to r1's DS4009 checker-accepts/lowerer-refuses family.

Probes: probes/lane-linkprobe2/{r2a-registry-git,r2b-conditional-rows,r2c-pubpkg,r2d-named-impl,r2e-generic-head} with README (commands + observed goldens). Run notes: the r2a manifest pins the producer's deterministic bundle hash (ds save reproduces 64a584c3... from the committed sources); the r2b/r2d warm replays and every refusal shape were captured from the committed tree.
