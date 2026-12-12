---
id: startup-ambient-decode-lazy
description: One flat or lazy-section decode seam over the ambient artifact family (.dsi 15.8%, .ast 14.8%, dsmod splice 4.9% of a cold run's Ir)
status: open
priority: 2
type: task
tags: [perf, startup]
created_at: 2026-12-08T21:26:06.225403117Z
updated_at: 2026-12-08T21:26:06.225403117Z
---
The ambient artifact decode family owns 19.67M Ir of a 55.35M-Ir cold trivial run (35.5%; measured 2026-12-09, lane-startup callgrind, see startup-fixed-cost-attribution): the ambient .dsi decode + serve materialization 8.76M (postcard struct-walk 4.55M, ServedTables rebuild 2.06M, consts IdTable 1.97M), the ambient .ast blob decode 8.20M (serde Deserialize over 188 KB, ~44 Ir/byte), the ambient dsmod splice serve 2.71M. A script-cache-hit run skips all three, so this is cold-first-run and cache-miss cost only. The lever: a flat (fixed-width, offset-table) or lazy-section decode over the same embedded bytes, keeping every serving seam's validating checks and the pure-cache contract (G3.5 already contracts fixed-width position-independent sections for dsmod; the .ast/.dsi artifacts are postcard today and may need their own representation ruling). The served-prefix body-walk extension — the only bigger face (26.6%) — stays barred by card 49's G3.5 note, which is what ranks this first. Trigger is already met: the measurement exists; a lane needs the artifact-representation ruling (human) before format work starts.
