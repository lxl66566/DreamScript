---
id: lspaudit2-residuals
description: "dsi/lsp audit residuals: the duplicate-open gate freeze, the stat-memo window, the None-keys row"
status: in_progress
priority: 3
type: task
tags: [audit, lsp, dsi]
assignee: lane-lsp
created_at: 2026-12-06T00:07:28.141194276Z
updated_at: 2026-12-06T19:39:37.528331686Z
---
Near-misses and read-only verdicts from the fresh-eyes audit of the dsi format, the linked tier, the publish cycle, and the session state machine (lane audit-lsp2, branch lane/audit-lsp2). The one confirmed defect landed as a fix with its pin: a didChange that moves another open document's verdict never republished that document — the open and the close fan out, a change only scheduled its own document's publish, so renaming away a duplicate in one file left the other file's DS2005 marker on the client until an open/close/save touched it again (red-checked over the wire harness, `crates/ds-lsp/tests/edit_fanout.rs`; fix in `Backend::schedule_republish` beside `did_change`, `crates/ds-lsp/src/server.rs`).

1. A duplicate didOpen on an already-open document whose new version runs behind the gate's `last` freezes that document's publishes until the client's versions climb past the stale tag: `publishable` drops every behind-tag and `reported` never lowers. A spec-violating client shape (didOpen on an open document), and the gate comment records the reuse as deliberate; the close/reopen cycle resets the gate (`last = None`), so the honest path is clean. A guard would be a `did_open` reset of `last` when the entry was never closed — an explicit ruling on the duplicate-open shape first.

2. The linked-surface memo's freshness rides `resolution_fingerprint`'s per-directory stat memo (`path_dep_hash` keys `(path, mtime, len)` in `crates/ds-cli/src/package.rs`): an in-place dep edit preserving byte length within one mtime tick could answer stale surfaces. Any stat drift re-derives the content hash and the artifact decode re-keys on identity, so the window needs a hostile clock, not a live path.

3. `keys_for` (`crates/ds-cli/src/lsp.rs`) records `(None, keys)` when the fingerprint read fails but resolution succeeds — one stale-key window that self-heals on the next fingerprint miss.

Read-only verdicts, probed or traced and clean: the .dsi digest covers the whole body (version byte plus postcard payload) and every header byte is compared against caller-held expectations before any parse, so a hostile file corrupts nothing the reader trusts ahead of verification (`decode_prefix`); `header_serves` answers presence probes alone (the run-cache back-fill) and every consumer decodes fully; the LSP's serving path (`dep_surface`) runs `decode_prefix` then the full `serve_prefix` conversion, so the decode-only fuzz leg's gap (card `dsiaudit-dsi-serve-fuzz-leg`) reaches no serving path; the token cache keys on the global revision and identical-text writes no-op, so post-edit tokens cannot serve; the session edges hold (a request racing shutdown answers by worker FIFO or channel close, a close mid-analysis queues behind it, negotiate precedes any document open); the surface band's `leading` (`package_ambient_files`) matches the generation's registration on both consumer sites.
