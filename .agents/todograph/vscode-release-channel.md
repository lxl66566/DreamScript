---
id: vscode-release-channel
description: "The vsix builds only by hand and the extension version is unrelated to the language version: pick the channel and the versioning"
status: done
priority: 1
type: decision
tags: [release]
assignee: lane-vscode-cluster
created_at: 2026-12-04T11:29:39.802050586Z
updated_at: 2026-12-05T21:54:32.669639106Z
done_at: 2026-12-05T21:54:32.669639106Z
---
The extension is versioned on its own (0.1.0) while the workspace reads 0.3.0, and no automation builds its vsix: `pnpm package` runs by hand, release.yml ships the `ds` binaries alone, and ci.yml only runs the pnpm verify chain. Runtime discovery is sound and pinned (a plain name probes PATH under PATHEXT, a missing binary refuses loudly at activation, editors/vscode/src/server.test.ts). Open: the channel (marketplace publish with its token, an asset beside the release archives, or a hand-built vsix) and whether the extension version tracks the language version it requires.
Machine ruling (2026-12-06): the vsix ships as a release asset beside the ds binaries — release.yml builds it (pnpm package in editors/vscode) and uploads it with the release artifacts; no marketplace publish for now (no token infrastructure; revisit when one exists). The extension version tracks the language version line: bump package.json to 0.3.0 this round and it moves with the workspace version going forward.