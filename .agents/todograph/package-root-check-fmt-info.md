---
id: package-root-check-fmt-info
description: ds check ., ds run ., and ds fmt . reject a package root; ds info . recursively unions files and can duplicate surfaces. One root story for the verbs
status: open
priority: 2
type: task
tags: [cli, pkg]
created_at: 2026-12-10T20:32:03.633307269Z
updated_at: 2026-12-10T20:32:03.633307269Z
---
Review finding #21 (verified, /tmp/dsprobe-me/pkg): `ds check .`, `ds run .`, and `ds fmt .` reject a package root while `ds test` takes one, and `ds info .` recursively unions files and can duplicate surfaces. r7-cache-parse-shape already made a package root serve an entry-script artifact on the run cache face; this card owns the verb-level contract - one package-root story across check, run, fmt, and info. P2.
