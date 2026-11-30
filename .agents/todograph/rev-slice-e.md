---
id: rev-slice-e
description: "Slice E: impl rows fold into a re-exporter's surface with origin link positions, so facade packages dispatch"
status: open
priority: 2
type: task
tags: [M7, linking]
created_at: 2026-11-29T21:05:11.38791844Z
updated_at: 2026-11-29T21:05:11.38791844Z
---
Impl facts are built only from the declaring package's own compile (ImplFact::member_facts walks analyzed.asts, import.rs:780-955; consumer link dedup keys on fact equality, resolve/package.rs:574-584), so a consumer importing only a re-exporter sees the trait and type but none of the origin's impl rows and every dispatch refuses DS2013. The surface build (ds-cli/src/package.rs entry fold at 1318-1340) folds the origin package's impls/inherent fact lists into the re-exporter's member surface with the origin link position stamped (the positions/order machinery already assigns it for exports); the existing ImplFact-equality dedup makes double-import safe. No wire change, facts already ride each package's own .dsi. Risks: re-export cycles need first-occurrence positions plus a seen-set; a re-exported impl whose origin did not serve it must surface at the dispatch site (DS2013 naming the re-export chain) rather than silently vanish. Watch the same-file overlap with rev-b7-impl (package.rs:859-889 ensure_artifact) — different hunks, rebase discipline applies. Tests: three-package fixture (origin declares trait+impl, middle pub imports both, leaf imports middle only and dispatches), leaf importing origin+middle dedups to one row, served-vs-fresh pin.
