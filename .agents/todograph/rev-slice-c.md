---
id: rev-slice-c
description: "Slice C: the 172 json arm — the ambient-shared declaration identity across the four binding-gate sites, tag-id check at the seeding site"
status: in_progress
priority: 1
type: task
deps: [rev-slice-a]
tags: [M7, linking]
assignee: lane-f2
created_at: 2026-11-29T21:05:02.800241795Z
updated_at: 2026-11-29T21:43:20.524429791Z
---
Scope per the corrected 172 body: implement the ambient-shared declaration arm at the registration gate (resolve/package.rs:777-783) keyed on the reserved package's entry plus the consumer's own ambient atom, recording foreign_type_defs.insert(name, ambient_def) with provenance instead of minting, so validate_member (995-1017), type_refusal (1168-1176) and the foreign_type_def consumer sites answer the ambient def unchanged; the shared arm must apply in union positions (json | parse_err) where today's word-shaped equivalence arm never does. Tag-id agreement validated at the seeding site per the corrected body. Then the json driver impls reach the derive synthesis: pin a std-declaring root deriving to_json/from_json over its own struct end to end, case-label doors over case_def_for_use (reserve.rs:119-127), and the DS2052 root-impl shadowing pin (package.rs:596-620). The deps on rev-slice-a is file-conflict sequencing (same ds-check/dsi region) plus the union leg's payloaded floor; the core json arm itself is independent.
