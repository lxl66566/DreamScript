---
id: ds-new-skeleton
description: "ds new writes only ds.pkg: no main.ds, tests/ layout, README, or .gitignore, so a fresh package is neither runnable nor testable without hand-written files"
status: open
priority: 3
type: task
tags: [pkg, dx]
created_at: 2026-12-10T20:32:03.669369878Z
updated_at: 2026-12-10T20:32:03.669369878Z
---
Review finding #24: `ds new` writes only `ds.pkg`, so a fresh package is neither runnable nor testable without hand-written files. r3-scaffolding landed ds new/init/link with manifest-only scope (done); this card is the runnable-skeleton slice - an entry file, a tests/ layout, and README/.gitignore - kept consistent with whatever model test-main-composition-model settles for the test layout. P3.
