---
id: link-dsmod-reseat-owed
description: "Four ds-cli artifact identity gates fail at the da622804 branch point: the checked-in ambient/std dsmod drifted from fresh generation; reseat owed"
status: done
priority: 2
type: task
tags: [link, diag]
created_at: 2026-12-07T22:54:52.245250256Z
updated_at: 2026-12-07T23:01:00.61010921Z
done_at: 2026-12-07T23:01:00.61010921Z
---
Failing at da622804 WITHOUT any fact-walk change (verified 2026-12-08 by lane-tprows over a scratch worktree at that commit, no code applied): `ambient_dsmod::tests::the_artifact_matches_a_fresh_generation`, `std_dsmod::tests::the_artifact_matches_a_fresh_generation`, `source::tests::the_served_module_matches_a_fresh_one`, `source::tests::the_std_package_compile_serves_the_bundle_family` — all "artifact drifted; regenerate with `cargo run -p ds-cli --example gen-ambient-dsmod`". The likeliest drift is the spans-carrying lowering round 504683d7 (ds-lower finalize.rs, ds-mod module.rs) landing without the generator reseat card 184 practiced ("the two dsmod generators reseated last-in-order over the final tree"). The ambient compile carries no imports, so the link-fact walks are not involved; the drift is a lowering/format byte change, not a link face. Remedy: rerun both gen examples over the final tree, commit the reseated artifacts, all four gates green.
## Landed 2026-12-08 (manager, machine)

Reseat executed: gen-std-dsmod and gen-ambient-dsmod regenerated both embedded artifacts over the span-carrying lowering (42f2ebc0); the three identity gates (ambient/std artifact-vs-fresh, served-vs-fresh) run 60/60 green.
