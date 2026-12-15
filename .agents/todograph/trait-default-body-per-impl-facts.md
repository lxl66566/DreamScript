---
id: trait-default-body-per-impl-facts
description: Re-walk trait default bodies per impl so consuming default bodies over claim-free bounded impls check instead of refusing
status: in_progress
priority: 2
type: task
tags: [check, linearity, trait]
assignee: r16pimpl
created_at: 2026-12-12T21:06:54.50172647Z
updated_at: 2026-12-12T21:16:45.473745072Z
---
The landed ruling (trait-default-receiver-consume, 2026-12-13) stamps the trait's minted `Self` non-copyable, so a default body's receiver has the conservative unknown-affinity fact: every consuming dispatch off it refuses DS3005, even over a provably claim-free impl, and consuming default bodies must re-declare the member in the impl. This card is the precision half of the original option 2: re-walk each trait default member body per impl (the way the type walk's instance expansions re-walk bodies), driving the receiver's affinity and claims from the concrete receiver type, so a consuming default body over a bounded claim-free impl checks and runs instead of refusing. Scope guards: the trait-level walk keeps the conservative fact as the fallback (an impl-less trait still checks honestly); per-impl diagnostics must dedup so a body walked under N impls reports each finding once; the lowering keeps the ONE shared default body, so the re-walk is a check-side fact pass only, never per-impl bodies. The sibling face this ruling recorded: a statement-position consuming dispatch off a borrowed claim-carrying receiver keeps the borrow-copy discipline at the check (value dies in frame) while the lowerer's staging refuses DS4009 — pre-existing, shared with inherent receivers, runtime-sound; the same per-impl fact pass or an escape widening may close it, measure before widening.
