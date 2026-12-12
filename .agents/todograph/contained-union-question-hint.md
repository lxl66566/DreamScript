---
id: contained-union-question-hint
description: The ? containment refusal and the multiword union interpolation refusal state the rule in compiler vocabulary without naming the user-facing workaround
status: done
priority: 2
type: task
tags: [M6, dx, check-diagnostics]
assignee: lane-diag
created_at: 2026-12-10T19:51:56.359540324Z
updated_at: 2026-12-10T20:26:15.535225101Z
done_at: 2026-12-10T20:26:15.535225101Z
---
## Current state
Review findings #11/#12 in docs/reviews/2026-12-11-language-and-dx-review.md, section 6.2.

- `?` over a fully contained union answers DS2002 "every member propagates" and does not suggest the annotated binding (`const t: string = read_file(p)?`) or the direct tail spelling that both work.
- Multi-word union interpolation (`"${maybe_string}"` over `string | none`) refuses with the keyed-chain staging sentence; the check-time message should name the extraction workaround (unwrap_or / is / match). The tutorial already states the boundary.

Both are check-time diagnostic voice changes; no semantics change. Keep the error codes and spans, improve the message + suggestion/notes.

## Next slice
Match the house diagnostic voice (see existing two-span move errors and missing-show notes for tone); add check-level pins for both messages.
