---
id: cliaudit2-info-doc-walk-dup
description: ds-cli info.rs and doc.rs each hold a private copy of the file-or-root member walk and the plain-diagnostics error fold
status: done
priority: 3
type: task
tags: [ds-cli, dedup]
assignee: lane-clifix
created_at: 2026-12-04T04:39:28.225761415Z
updated_at: 2026-12-04T04:46:47.476283806Z
done_at: 2026-12-04T04:46:47.476283806Z
---
Evidence: crates/ds-cli/src/info.rs:168 `fn members` and crates/ds-cli/src/doc.rs:188 `fn member_files` are the same file-or-root member walk (file target -> [target]; else walk_sources + sort + a no-.ds-source bail), and info.rs:150 `fn plain` and doc.rs:261's parse-refusal map duplicate the render-every-diagnostic-into-the-error-message shape over ds_diag::human/render. The two spells differ only in message text and minor assertion order. Proposed slice: one shared `fn member_files(target) -> Result<Vec<PathBuf>>` under crate::package beside walk_sources, both verbs calling it; the plain-diagnostic error folding can ride the same pass or stay if the verbs' renderers stay deliberately distinct. Re-key note: a run-path source edit re-keys the checked-in dsmods; reseat both examples over the final tree in the same commit.