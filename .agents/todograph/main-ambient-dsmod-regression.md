---
id: main-ambient-dsmod-regression
description: ds-cli bin ambient_dsmod test the_embedded_artifact_serves fails on bare main since 205c38a9 (the @std args face); passed at d9d5f1c7
status: done
priority: 2
type: task
tags: [regression]
assignee: r15regress
created_at: 2026-12-12T05:21:42.895455718Z
updated_at: 2026-12-12T19:55:30.557446849Z
done_at: 2026-12-12T19:55:30.557446849Z
---
Main regression introduced by 205c38a9 (the @std args face), bisected on bare main by lane-fnparam on 2026-12-12 (machine-verified).

Failing test: ds-cli::bin/ds ambient_dsmod::tests::the_embedded_artifact_serves - passes at d9d5f1c7, fails at 205c38a9 (0.008s).

Next slice: regenerate the embedded ambient dsmod artifact to match the args face landing, or fix whatever the artifact gate is tripping on.

2026-12-13 (r15regress, resolved): The artifact needed no regeneration — a3f5f10d already regenerated it and the_artifact_matches_a_fresh_generation passes. The failure was the hardcoded tail pin in ambient_dsmod::the_embedded_artifact_serves: it asserted the table ends on the fs face path_file_name body, but the args face rides after fs in the merged composition, so the last entry is now args_split_flag (0.008s assertion panic, not a serve refusal). Fix (3e5874b1 on lane/r15-regress): the pin re-seats on the args face; the append-stability invariant comment is unchanged in substance. Evidence: nextest -p ds-cli binary(ds) 154/154 pass.
