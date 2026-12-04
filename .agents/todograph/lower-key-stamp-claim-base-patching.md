---
id: lower-key-stamp-claim-base-patching
description: The key-stamp block patches claim_base_at back to None; correctness rides on the key's claim being extracted before any element slot assigns the base
status: open
priority: 3
type: task
tags: [lower, deinit]
created_at: 2026-12-03T18:47:45.698390091Z
updated_at: 2026-12-03T22:28:13.101295591Z
---
Review of 654ea609/347b9a2b: in func/calls/stage.rs the key-stamp block patches claim_base_at back to None, undoing the assignment the key's own moves path just made; correctness rides on the key's claim being extracted and taken before any element slot sets claim_base_at (the map value is arg 2 today). A per-side variable (as key_claim/key_claim_at already do) would remove the ordering coupling. Related from the same review: the probe relaxation tests the base word alone (has_claim(arg_val.place.base)) while a claim can anchor at base+offset — safe today because the key is one machine word and wider keys refuse earlier, but the gate misses offset-anchored claims if wider key spans ever land; and copyable.rs keys the chan container exemption on the atom name "chan" where the resolved ambient declaration id is the stated contract in the comment.
2026-12-04 (queue triage): premise re-verified at b03549ef — func/calls/stage.rs:1222 sets claim_base_at and :1270 patches it back to None, the ordering coupling stands. The copyable.rs reference above moved: the chan container exemption now keys on the atom spelling in shape.rs chan_payload (heap_arg(ty, "chan", 0), crates/ds-lower/src/shape.rs:1653), and the resolved-declaration-id contract comment rides the same seam.