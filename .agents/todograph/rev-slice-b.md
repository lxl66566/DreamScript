---
id: rev-slice-b
description: "Slice B: supertrait crossing after the adjudicated local ruling — obligations at the impl door, evidence stays per-instance, supers ride the TraitFact"
status: in_progress
priority: 2
type: task
deps: [rev-slice-a]
tags: [M7, linking, design]
assignee: lane-b3
created_at: 2026-11-29T21:05:02.807609093Z
updated_at: 2026-11-29T21:58:02.700468181Z
---
Local ruling ADJUDICATED 2026-11-30 (obligation propagation, no member merging, modus ponens as a theorem): an impl of derived requires an in-scope instance of each super over the impl's head — checked in declare_instance (decls/instance.rs:110-206) via instance_solve::resolve (instance_solve.rs:107) with the impl's bounds as assumptions, refusing DS2013 naming the super and head; the impl never spells base members. Derived evidence serves a base bound through the base instance directly (the obligation guarantees existence), so no solver, evidence-word, or CALLG change; membership extends transitively through register_supers (shape.rs:178-186) so is-tests and hole members read the set face; refuse super cycles at trait declaration (the condition-cycle precedent, instance_solve.rs:31-33). Rejected: Rust's vtable-upcasting shape (member-registry merging across supers, dispatch targeting rows the impl does not spell) as interface-hierarchy machinery. The deps on rev-slice-a is file-conflict sequencing in import.rs/dsi. Implementation: record supers at declaration (only type-checked today, resolve/file.rs:140); lift the !supers.is_empty() producer gate (import.rs:604-606); carry supers: Vec<String> in TraitFact (import.rs:273-283, name-keyed); consumer mint writes them in install_foreign_trait (foreign.rs:154-215); consumer impl obligations run through the foreign_type_def route (instance.rs:70). Tests: lift the first leg of a_linked_traits_supertrait_and_associated_type_keep_their_selection_refusal (ds-cli/tests/package.rs:3342): derived+base cross, consumer impl satisfied by a linked base impl runs, missing base impl refuses at the impl door, a base-bound generic call dispatches over a derived-implemented receiver, sealed-super interaction pin, served-vs-fresh pin. Associated types stay refused (import.rs:615-618), a full round of their own. Record the ruling in docs/en/design-decisions.md with the landing commit.
Correction from rev-slice-a: no dsi payload bump exists or is needed for fact rows, TypeFact never serializes; the dep on rev-slice-a stands as file-conflict sequencing only.