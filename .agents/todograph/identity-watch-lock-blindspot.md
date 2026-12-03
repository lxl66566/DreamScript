---
id: identity-watch-lock-blindspot
description: A lock-only edit does not re-fire the identity build script's rerun-if-changed, so the fresh-fold gate passes on a stale DS_BUILD_ID
status: open
priority: 2
type: task
tags: [M7, ci, build]
created_at: 2026-12-02T22:41:42.997976959Z
updated_at: 2026-12-02T22:41:42.997976959Z
---
Found beside the LSP registration keying round (2026-12-03, lane ce round 2, commit 9b9180a3): adding a direct ds-pkg edge to crates/ds-lsp/Cargo.toml re-keyed DS_BUILD_ID through Cargo.lock, but the build_identity_watch fresh-fold gate ran GREEN on the stale identity before the generators' rerun landed — the lock edit evidently sits outside the build script's rerun-if-changed set, so the emitted env stayed stale and the fresh fold agreed with the equally stale baked header. The lane caught it by regenerating and seeing bytes move; both dsmods are reseated correctly on main today, but the WATCH remains blind to lock-only edits.

Next slice: add Cargo.lock (and the workspace Cargo.toml if it folds) to the build script's rerun-if-changed inputs beside the watched src paths, and extend the every_input_is_watched_where_it_folds pin to prove a lock-only edit flips the emitted identity (a temp-tree pin or a fold-input listing pin, whichever the watch test conventions support).