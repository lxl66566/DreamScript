---
id: rev-slice-d
description: "Slice D: the deinit-carrying struct crossing — Struct fact carries the hook index, the consumer's claim set admits foreign defs"
status: in_progress
priority: 2
type: task
deps: [rev-slice-a]
tags: [M7, linking, memory]
assignee: lane-f3
created_at: 2026-11-29T21:05:02.814813521Z
updated_at: 2026-11-29T22:42:02.176008206Z
---
The producer gate excludes any struct with a deinit member from facts (import.rs:470-486 collecting, of_def refusing at 566-568), and the consumer plans hooks from the AST only (plan_deinits ds-lower/src/lib.rs:844+, deinit_structs 815-842), so a foreign struct's binding deaths skip the hook. Fact: TypeFact::Struct gains deinit: Option<u32>, the hook body's index in the producer's function table found by the plan's naming like InherentFact::member_facts does (import.rs:1084-1091, functions.iter().position); a deinit body staging runtime evidence or carrying an effect row keeps the producer refusal (the refused_default_bodies class, import.rs:1113-1134). Consumer: install_foreign_struct (foreign.rs:25-73) records the def into a decls-backed deinit set; deinit_structs/plan_deinits gain an Analyzed-sourced arm so the foreign def enters declared_deinits (ds-lower/src/shape.rs:351-358) and the hook stages as a foreign FuncRef (plain-CALL cross-module dispatch, the inherent seam). Claims key by atom (atom_declares_deinit, shape.rs:821-836) so every claim site inherits once the set includes the foreign def. Wire: Struct row gains the optional index, dsi payload bump (share rev-slice-a's bump round when windows align). A generic deinit-carrying struct keeps the CALL_GENERIC seam refusal (lib.rs:838-842). Tests: counting deinit crossing; consumer binding death, var re-store, return transfer, tuple-element claim each fire the linked hook; served-vs-fresh pin; producer refusal for an evidence-staging deinit body. The deps on rev-slice-a is file-conflict sequencing (import.rs/foreign.rs/dsi).
Correction from rev-slice-a: no dsi payload bump is needed for fact rows, the Struct row's deinit index rides whatever encoding row the fact already uses; the dep on rev-slice-a stands as file-conflict sequencing only.