---
id: d2-seam-prefixes
description: D2 private @std seam names squat the flat value namespace - prefix per owning face, sweep bare uses, point the duplicate diagnostic at the member form
status: in_progress
priority: 2
type: task
tags: [review-2026-12-01, stdlib, design]
assignee: lane-u
created_at: 2026-11-30T23:27:38.59744827Z
updated_at: 2026-11-30T23:27:38.698455167Z
---
Review 2026-12-01 item D2: the private @std seam functions (trim/split/len/map/filter/first/collect/sort/join and kin) squat the flat value namespace - a user declaring fn len refuses duplicate against a name they are meant to consume in member form. RULING: rename the private seams with owning-face prefixes following the str_trim precedent, so the flat names free for user code; keep the member tier as the public face. Survey the seams first (ambient.ds private fns + std_members.ds rows), pick the prefix scheme per owning face where a face prefix exists (str_/list_/map_/...), a uniform fallback where none does, and keep every public member spelling unchanged. Then sweep every bare use of the renamed seams across the corpus, examples, tutorial, README, conformance, and test spellings (the merged-ambient round made these resolve everywhere, so the sweep is the load-bearing part). Finally: the duplicate-declaration diagnostic for a name that now only exists as a member gains a did-you-mean pointing at the member form (follow the C3 lane's suggestion conventions). Record the naming ruling in docs/en/design-decisions.md (one entry, terse). Artifact regen chain in the same commit as the ambient change; the manager re-runs it after merge regardless.
