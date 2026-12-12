---
id: package-root-check-fmt-info
description: ds check ., ds run ., and ds fmt . reject a package root; ds info . recursively unions files and can duplicate surfaces. One root story for the verbs
status: done
priority: 2
type: task
tags: [cli, pkg]
assignee: lane-cli
created_at: 2026-12-10T20:32:03.633307269Z
updated_at: 2026-12-10T22:06:47.258231629Z
done_at: 2026-12-10T22:06:47.258231629Z
---
Review finding #21 (verified, /tmp/dsprobe-me/pkg): `ds check .`, `ds run .`, and `ds fmt .` reject a package root while `ds test` takes one, and `ds info .` recursively unions files and can duplicate surfaces. r7-cache-parse-shape already made a package root serve an entry-script artifact on the run cache face; this card owns the verb-level contract - one package-root story across check, run, fmt, and info. P2.

Landed (lane/r12-cli 9067b532, machine): one shared resolution in package.rs - a directory target names a package root (the ds.pkg inside declares the package, the main.ds beside it is the entry), the root stands alone (never beside files). check expands to the member set (entry first, every walked member beside it); run resolves the root to its entry through the existing package path (run_source/run_package grew a file parameter, no second resolution); fmt formats the package's own ds files - the walked members plus the tests tree's entries (crate::test::test_paths over the run's own discovery); info's member_files dedupes the .ds link aliases the walk admits by canonical path (std fs::same_file does not exist on this toolchain's std - canonicalize is the identity). The duplicate-surface probe: a .ds symlink beside its target walked twice and rendered greet twice; now once. The walk itself is untouched (the compile face's DS2005 twin-member refusal stands). Pins: crates/ds-cli/tests/cli_package_root.rs - the member-set check with a planted linked-member refusal, the entry run, the fmt round-trip over members and tests, the deduped surface, the one-way refusals, and the file targets' regression guard. Verbs' e2e neighbors green (check/run/fmt/info/test_cmd/parity 92, package/dsi/doc/run_cache 190).