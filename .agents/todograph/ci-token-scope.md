---
id: ci-token-scope
description: ci.yml has no top-level permissions block; jobs outside vscode run with the repository default token scope
status: done
priority: 2
type: task
tags: [ci]
created_at: 2026-12-04T07:38:13.805291464Z
updated_at: 2026-12-04T10:50:22.869164054Z
done_at: 2026-12-04T10:48:15.801932228Z
---
`ci.yml` declares no top-level `permissions:` block, so every job outside `vscode` (which scopes its own token) runs with whatever the repository default grants. Least privilege would be a top-level `permissions: contents: read` with `vscode`'s existing `pull-requests: read` beside it. Not flipped here because the token scope is a repository-policy default, and a stricter default can fail a job that later needs a write scope.

## Closed 2026-12-04 (lane cihygiene)

`ci.yml` declares `permissions: contents: read` at the workflow top. Each job's need:

- `fmt`, `tools`, `test`, `doc-test`, `miri`, `ds-fmt`, `pin-bake`, `docs`, `bench-smoke`, `bench-goldens`: `contents: read` only. Every one checks the tree out; the caches (`kache-action`, `taiki-e/install-action`) run on the runtime token, and `dtolnay/rust-toolchain` reads no API scope.
- `vscode`: keeps its job-level block (`contents: read`, `pull-requests: read`) for `dorny/paths-filter`'s pull-request file list. A job-level `permissions` replaces the workflow's rather than merging into it, so its `contents` scope is restated there.

`release.yml` scopes its own `contents: write` for the tag build. `fuzz.yml` carries no top-level block yet and still runs on the repository default; its jobs only check the tree out, so the same one-liner applies there.
Landed at 4cd1c7f8.
