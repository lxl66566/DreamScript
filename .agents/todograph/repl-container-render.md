---
id: repl-container-render
description: REPL answers render lists, maps, and bytes as <object N> and tuples across several lines; strings render correctly. Give containers a real answer render
status: in_progress
priority: 3
type: task
tags: [repl, dx]
assignee: lane-cli
created_at: 2026-12-10T20:32:03.704626973Z
updated_at: 2026-12-10T21:45:57.061327823Z
---
Review finding #20 (verified with piped REPL input): REPL answers render lists, maps, and bytes as `<object N>` and tuples across several lines, while strings render correctly. Partly accepted boundary: a7-cli-print-result-string landed the string render in the shared print seam and deliberately kept `<object N>` for every other heap kind, and cli-print-tag-atom-index owns the tag face; this card is the container render for the REPL answer face and the seam it shares, tuples included. showaudit-container-show's show-impl surface is the deeper substrate this can ride or defer past. Cosmetic, P3.
