---
id: linked-payloaded-case
description: A linked enum's payloaded cases are neither constructible nor matchable at a consumer; local enums answer both fine
status: done
priority: 3
type: task
tags: [M7, M, correctness]
created_at: 2026-11-29T12:45:54.947626228Z
updated_at: 2026-12-01T13:17:45.319742361Z
done_at: 2026-12-01T13:17:45.319742361Z
---
Residual recorded by the linked-enum-cycle lane (2026-11-29): the foreign enum mint now serves a self-referencing payload (the early-row pre-mint), but a linked enum's PAYLOADED cases remain neither constructible nor matchable at a consumer — the consumer cannot spell toml::t_string { ... } against a linked package, nor match on such a case. Local enums construct and match fine; the gap is the linked surface's case-atom/fact vocabulary alone. The toml_use fixture's comment records the live instance (crates/ds-cli/tests/fixtures/toml_use).

This is the same seam class item 180's template replay opened for generic bodies: the consumer needs the case's construction and match facts to cross the link (a case atom resolvable through the foreign type's row, a member arm the checker's match coverage accepts). Investigate what the .dsi/dsmod case facts carry today and whether the mint can register the case atoms as first-class members of the linked enum's row; a design round may be needed before the lift. New diagnostic or refusal classes follow the repo's rule: an impossible construction refuses at the check, never a runtime trap.