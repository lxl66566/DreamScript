---
id: main-ambient-dsmod-regression
description: ds-cli bin ambient_dsmod test the_embedded_artifact_serves fails on bare main since 205c38a9 (the @std args face); passed at d9d5f1c7
status: open
priority: 2
type: task
tags: [regression]
created_at: 2026-12-12T05:21:42.895455718Z
updated_at: 2026-12-12T05:21:46.699511306Z
---
Main regression introduced by 205c38a9 (the @std args face), bisected on bare main by lane-fnparam on 2026-12-12 (machine-verified).

Failing test: ds-cli::bin/ds ambient_dsmod::tests::the_embedded_artifact_serves - passes at d9d5f1c7, fails at 205c38a9 (0.008s).

Next slice: regenerate the embedded ambient dsmod artifact to match the args face landing, or fix whatever the artifact gate is tripping on.
