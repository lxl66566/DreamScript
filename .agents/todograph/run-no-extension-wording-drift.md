---
id: run-no-extension-wording-drift
description: ds run answers a package-root refusal where build_input_face pins the no-extension wording; the pin or the wording needs re-seating
status: open
priority: 2
type: task
tags: [cli, diag]
created_at: 2026-12-11T04:12:36.30113478Z
updated_at: 2026-12-11T04:12:36.30113478Z
---
Found by the 2026-12-12 lane-nursery re-verification (card nursery-deadlock-misreport): `ds-cli::build_input_face the_same_input_refuses_through_run_with_the_same_fact` fails on the unmodified main tree — `ds run` over an extension-less directory answers `holds no ds.pkg; a directory target names a package root`, while the pin expects `has no extension; ds run executes .ds sources and .dsmod modules` (the parity with `ds build`'s wording is the test's anchor). A run-path refusal wording drift; decide which refusal class owns a no-extension directory and re-seat the pin or the wording.
