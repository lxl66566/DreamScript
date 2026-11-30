---
id: rev-reexport-via-note
description: The DS2013 re-export chain note names final origins only; decide whether ForeignEntry gains a via hop
status: done
priority: 3
type: decision
tags: [diagnostics, packages]
created_at: 2026-11-30T12:44:41.80740545Z
updated_at: 2026-11-30T14:14:58.233849446Z
done_at: 2026-11-30T14:14:58.233849446Z
---
Landed 2026-11-30 in 89e55f0f: the DS2013 refusal at a facade dispatch names the crossed re-export chain through the final origins only (`@deep`), because `ForeignEntry.origin` is the flattened origin and carries no middle hop. Naming the intermediate re-exporters (`@lib`) needs a `via` field on `ForeignEntry` (or its fact seam) that survives surface flattening, touching roughly 40 construction sites across fuzz, ds-lower, and ds-lsp tests. Decide whether the fuller chain is worth the field, and if yes carry it through the fold and the refusal note.
Ruled 2026-11-30 by the author: keep the chain note naming the final origins only. The middle hop answers a question the user's own import statement already answers and adds nothing to locating the fault, so no via field rides the surface facts and the .dsi wire format stays untouched. Revisit only if real users report being misled by the note; if the cheap variant (deriving the direct re-exporter at the refusal site) ever becomes free, it may land as a polish item, and the full via chain waits for a .dsi version bump that some other change already forces.
