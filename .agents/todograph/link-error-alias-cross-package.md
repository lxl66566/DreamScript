---
id: link-error-alias-cross-package
description: A package alias over the ambient failure taxonomy refuses DS4021 both spellings; the tutorial's cross-package error-surface idiom is unservable
status: in_progress
priority: 2
type: task
tags: [link, diag]
assignee: lane-alias
created_at: 2026-12-07T22:02:46.418818901Z
updated_at: 2026-12-07T22:11:39.558871657Z
---
Minimal repro: probes/lane-linkprobe/e3-boxerr-ok (producer exports `pub type http_err = io_err::timed_out | net_err::refused` and a fn returning `int | http_err`; consumer imports the alias and ?-propagates into box_err) and e3b-alias-whole (alias spelled `pub type http_err = io_err | net_err` over whole enums).

Observed: DS4021 "cannot bind across packages: a cross-package type's layout and tag rows are the artifact round's link facts" on the alias selection in BOTH spellings, followed by a cascade (the fn's signature "names a foreign type", then per-use DS2004/DS2002 dupes — 5 diagnostics for one root cause). The link contract binds "aliases (a body over the same vocabulary ...)" and the tutorial's library-boundary idiom exists precisely for this crossing: "a package exports one alias as its whole error surface (pub type http_err = io_err::timed_out | net_err::refused | ...) and callers write their own wider unions around it — ?'s checked containment absorbs the alias's growth". The landed crossing suite (crates/ds-cli/tests/package.rs linked_payloaded_tag_facts_bind_and_run) only exercises an alias over the package's OWN tags (perr | uerr | werr), which does bind.

Expected: an alias whose body spells ambient taxonomy members (bare enum heads or qualified case members) binds across packages like an alias over the package's own tags; every error-surface package the tutorial describes is currently unservable, with box_err.of the only documented escape.

Ruling (machine-made, 2026-12-08, lane-alias): the alias fact crossing carries each side's resolved enum identity in the same name-keyed pair vocabulary the supertrait facts and the payloaded-tag facts already use (a Named word over the declaring name). A side names its declaration when (a) it is the producer's own eligible member (the co-derivation fixpoint's set), (b) a pub import re-export row of the member serves it, or (c) it is the ambient's own declaration - the leading ambient files' text every compile composes identically, non-generic and minted, so the name is the shared identity key. Whole-enum sides and qualified enum::case member sides both carry their enum's (or case's) identity; the qualified spelling resolves the tail scoped to the head's own case rows. A side none of the three routes serves keeps the alias fact home and the selection refuses DS4021 at its own span with the honest class. The consumer's mint lays each side onto its own entity for that name - the registered foreign rows first, the ambient-shared records next, then its own ambient namespace under the leading-file gate - never a mint of a second declaration; the consumer's own shadowing semantics stay untouched.