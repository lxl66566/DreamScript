---
id: relchk-workspace-publish
description: "check_release.py reads no publish.workspace inheritance: simplify the order printer to zero publishable members"
status: done
priority: 3
type: task
tags: [ci, release]
created_at: 2026-12-04T21:05:23.470761864Z
updated_at: 2026-12-05T14:30:37.433320996Z
done_at: 2026-12-05T14:30:37.433320996Z
---
Left by the crates-publish-policy landing (w8, 2026-12-05): the release graph still prints a hypothetical crates.io order because the checker does not follow workspace publish inheritance; the printer should answer zero publishable members.

The publish leg follows the inheritance and the order printer it existed for is gone: `[workspace.package] publish = false` is the gate, a member stating no own row inherits it, and a member's own `true` or registry list opts back in and refuses. The member set is read from `[workspace] members`, so an opt-in member outside `crates/` is not invisible to the gate. The self-test pins both answers — this tree prints `publishable members: 0`, and a fabricated opt-in (workspace-level enablement, `publish = true`, a registry list, a member the workspace names elsewhere) still detects.
