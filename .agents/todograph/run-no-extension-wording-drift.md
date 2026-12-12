---
id: run-no-extension-wording-drift
description: ds run answers a package-root refusal where build_input_face pins the no-extension wording; the pin or the wording needs re-seating
status: done
priority: 2
type: task
tags: [cli, diag]
assignee: lane-wording
created_at: 2026-12-11T04:12:36.30113478Z
updated_at: 2026-12-11T19:35:53.830527165Z
done_at: 2026-12-11T19:35:53.830527165Z
---
Found by the 2026-12-12 lane-nursery re-verification (card nursery-deadlock-misreport): `ds-cli::build_input_face the_same_input_refuses_through_run_with_the_same_fact` fails on the unmodified main tree — `ds run` over an extension-less directory answers `holds no ds.pkg; a directory target names a package root`, while the pin expects `has no extension; ds run executes .ds sources and .dsmod modules` (the parity with `ds build`'s wording is the test's anchor). A run-path refusal wording drift; decide which refusal class owns a no-extension directory and re-seat the pin or the wording.

Machine ruling, 2026-12-12 (machine-made, lane-wording): a directory target is a package-root concept, and the package-root refusal class owns the no-extension directory on every verb that takes directories — `ds run` answers `holds no ds.pkg; a directory target names a package root`, already pinned as the one story across run/check/fmt by `cli_package_root::the_root_resolution_refuses_one_way_on_every_verb`. The no-extension wording belongs to file targets: `ds run` over an extension-less file answers `has no extension; ds run executes .ds sources and .dsmod modules`, the file-level parity `ds build` mirrors in its own verb's words. The pin's premise drifted, not the wording: `build_input_face::the_same_input_refuses_through_run_with_the_same_fact` re-seated — the parity anchor is the extension-less file, and the directory's run refusal is pinned on the package-root fact in the same exit class. No source wording moved; goldens and the errors registry untouched.
