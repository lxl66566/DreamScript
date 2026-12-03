---
id: identity-watch-lock-blindspot
description: A lock-only edit does not re-fire the identity build script's rerun-if-changed, so the fresh-fold gate passes on a stale DS_BUILD_ID
status: done
priority: 2
type: task
tags: [M7, ci, build]
created_at: 2026-12-02T22:41:42.997976959Z
updated_at: 2026-12-02T22:48:33.941176605Z
done_at: 2026-12-02T22:48:33.941176605Z
---
Found beside the LSP registration keying round (2026-12-03, lane ce round 2, commit 9b9180a3): adding a direct ds-pkg edge to crates/ds-lsp/Cargo.toml re-keyed DS_BUILD_ID through Cargo.lock, but the build_identity_watch fresh-fold gate ran GREEN on the stale identity before the generators' rerun landed — the lock edit evidently sits outside the build script's rerun-if-changed set, so the emitted env stayed stale and the fresh fold agreed with the equally stale baked header. The lane caught it by regenerating and seeing bytes move; both dsmods are reseated correctly on main today, but the WATCH remains blind to lock-only edits.

Next slice: add Cargo.lock (and the workspace Cargo.toml if it folds) to the build script's rerun-if-changed inputs beside the watched src paths, and extend the every_input_is_watched_where_it_folds pin to prove a lock-only edit flips the emitted identity (a temp-tree pin or a fold-input listing pin, whichever the watch test conventions support).Repro at main (bbecc4f2, 2026-12-03, lane-iw): the premise does not hold.
The fold and the watch are one list (build_inputs::input_roots) and that
list has carried Cargo.lock since 03e099ae — twelve days before the
incident commit 9b9180a3 — so the lock was folded AND watched at the
incident too. Live proof: cargo's build-script fingerprint for ds-cli
records ../../Cargo.lock in RerunIfChanged.paths, and a lock mtime touch
alone dirties ds-cli and reruns the script ("Dirty ds-cli ... the file
crates/ds-cli/../../Cargo.lock has changed"). A whitespace-only lock byte
edit is not a usable probe: cargo itself normalizes the lock back on the
next resolve, so the edit self-cancels. The round's green must have had
another cause (most plausibly a gate binary predating the same
invocation's lock rewrite, not a watch omission); the watch is not blind
to lock edits.

Fold true inputs vs watched set, from fold_build_id itself: 10 bytecode
crates' src trees + manifests, Cargo.lock, 7 ds-cli run-path files — all
28 watched 1:1 (single list); GENERATED_ARTIFACTS are walked but removed
before hashing and sit inside the watched ds-stdlib tree; the workspace
root Cargo.toml is never read, so it needs no watch. No sibling gap of
the fold-reads-it-unwatched class exists.

Landed (2026-12-03, bbf6d5c8): the pin the card asked for, as a
temp-tree behavioral pin — a_lock_only_edit_flips_the_fresh_fold stages
a minimal workspace, flips the lock bytes alone then one manifest alone
and requires a fresh fold to move both times, while a generated dsmod's
bytes must leave it standing; validated red at base by dropping the lock
root from the input list. Structural watch coverage (lock.watch ==
../../Cargo.lock, kind File) was already pinned by
watch_spellings_and_keys_stay_pinned. Residual note, no action: the
generator example sources (crates/ds-cli/examples/gen-*-dsmod.rs) are
neither folded nor watched; their logic drift is caught by the drift
gates by design, not by the identity watch.
