---
id: lsp-diagnostics-split-publish
description: "Diagnostics publish resolve+check from the linked package but linearity/platform/pooled from the query values: two resolutions in one publish"
status: open
priority: 3
type: task
tags: [lsp]
created_at: 2026-12-03T18:47:47.366371196Z
updated_at: 2026-12-03T18:47:47.366371196Z
---
Review of 59b1f21d: Session::diagnostics publishes the resolve and check classes from the linked package's linking value but reads linearity, platform, and pooled classes from the package-free query values. If the link pass changes what those passes see over the same trees (an imported impl, a platform row), the classes can disagree inside one publish. Likely benign while those passes hold only per-held-document findings; the seam split is the record. Related residual already on lsp-linked-import-diagnostics's body: definition, completion, signature_help, and semantic tokens still read the package-free query package and answer nothing over a linked name, so hover resolves an import while go-to-definition answers empty and the two def-id spaces diverge per feature.
