---
id: r3-scaffolding
description: C8 no ds new/init/link; ds.pkg hand-written; pin hashes copyable only from ds save output; ds save demands an existing manifest against H6
status: done
priority: 2
type: task
tags: [review-2026-12-01, cli, pkg]
assignee: lane-r
created_at: 2026-11-30T21:41:46.199042934Z
updated_at: 2026-11-30T23:28:47.985430814Z
done_at: 2026-11-30T23:28:47.985430814Z
---
Review 2026-12-01 item C8. Scaffolding: ds new/init/link so a package does not start hand-written; the blake3 dep pins must not require copying from ds save output; ds save should generate the manifest (status.md M7 says core done but crates/ds-cli/src/save.rs:37 demands an existing one, against H6 "freezing what the script used into a generated ds.pkg"). Design the smallest face consistent with H6 before coding.
Landed on lane/r3-scaffold (7aee49ee). Face: ds init (cwd manifest, dir name + 0.1.0, refuses over an existing one naming it, grammar-invalid dir names refuse); ds new <name> (subdir below cwd, refuses an existing path and the reserved @std name); ds link <path> (path dep row named by the target's own manifest, creating the declaring manifest with init semantics when absent, refusing an existing row, /-separated grammar, no registry publishing); ds save over a manifest-free root generates ds.pkg freezing the imports' link names — @std pinned at the toolchain's own version and bundle content hash (the pin resolution validates), any other name refuses manifest-free with nothing written, self-named imports stay local — then the ordinary save reads it back, gate-compiles, installs. All writes are the canonical serializer's bytes; the notice for save's generation prints on stderr to keep stdout the saved token. Integration notes: docs/en/reference.md needs rows for init/new/link (and save's generation half); no ds-pkg API changes were needed (Manifest model + to_text covered everything); tests/package.rs save_refuses_empty_roots's manifest-free assertion moved from the old reading refusal to the member-walk refusal; the plain-import link name is the whole dotted path while a sigil import links its stem, so a link test's import spelling must match the row name's shape. Known pre-existing failure excluded from verification: ds-cli::package a_saved_dep_serves_a_package_run_and_build (the checked-in ambient artifact does not verify, manager-owned regen debt).