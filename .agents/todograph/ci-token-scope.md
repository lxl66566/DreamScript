---
id: ci-token-scope
description: ci.yml has no top-level permissions block; jobs outside vscode run with the repository default token scope
status: open
priority: 2
type: task
tags: [ci]
created_at: 2026-12-04T07:38:13.805291464Z
updated_at: 2026-12-04T07:38:13.805291464Z
---
`ci.yml` declares no top-level `permissions:` block, so every job outside `vscode` (which scopes its own token) runs with whatever the repository default grants. Least privilege would be a top-level `permissions: contents: read` with `vscode`'s existing `pull-requests: read` beside it. Not flipped here because the token scope is a repository-policy default, and a stricter default can fail a job that later needs a write scope.
