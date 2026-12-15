---
id: fmt-pin-gate-coverage
description: the ds-fmt corpus and fixture count pins join a gate that runs when conformance files land, so a corpus landing cannot drift them silently again
status: done
priority: 3
type: task
tags: [fmt, conformance, gate]
assignee: r18fmtgate
created_at: 2026-12-13T21:59:54.769431926Z
updated_at: 2026-12-13T22:19:48.959475394Z
done_at: 2026-12-13T22:19:48.959475394Z
---
Found on lane r18-smallpins (2026-12-14): crates/ds-fmt/tests/corpus.rs pins the conformance and ds-cli fixture .ds counts, and lane r18corpus2's lists_refusal.ds landing drifted the conformance pin (111 vs 112 files on disk) without any gate noticing — the ds-cli gate (cargo nextest run -p ds-cli) never runs the ds-fmt suite and no CI leg covers it, so the red sat on main until a ds-fmt lane ran the suite. Proposal: make the count pins part of a gate conformance landings actually run — either the ds-cli conformance.rs harness gaining the count assertions beside its own walk, or a CI leg running the ds-fmt suite (the corpus fixed-point test rides it) on conformance-touching landings. The pin itself moved 111 to 112 in the small-pins round.

Machine-made (lane r18-smallpins).
Landed (lane r18fmtgate, machine-made): the ds-fmt corpus suite joins the ds-cli gate as a path-included mirror — `crates/ds-cli/tests/fmt_corpus_gate.rs` holds `#[path = "../../ds-fmt/tests/corpus.rs"]`, the shape the fuzz legs already use so a target and its mirror can never drift. The ds-cli gate (`cargo nextest run -p ds-cli`) is what conformance landings actually run (CI's workspace test job is PR-gated off and push triggers only tags, so a CI-side line would have been nearly dead weight), and it now runs the count pins, the fixed-point walker, and the round trips: 6.1s wall here, ~13s at the profile's 2.5x two-core class factor, under the 60s default slow bound, and no new build weight (ds-cli already depends on ds-fmt, ds-parse, ds-diag, ds-corpus-path). The count literals stay asserted against the live directory listings inside the one shared file — no second copy to drift. Drift probe: a dummy conformance .ds flipped the leg red ("conformance .ds count drifted; move the pin with the corpus landing", 115 vs 114, exit 100); removing it went green (3.8s). Nothing committed from the probe.
