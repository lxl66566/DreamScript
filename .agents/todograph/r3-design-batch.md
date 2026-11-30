---
id: r3-design-batch
description: D2 @std seam names squat the namespace; D3 no shared cell; D4 demo residue; D6 trap texts; D7 checker state; D8 type vars; D9 comptime budget; D10 LSP
status: open
priority: 2
type: task
tags: [review-2026-12-01, design]
created_at: 2026-11-30T21:41:46.178565982Z
updated_at: 2026-11-30T21:41:46.178565982Z
---
Review 2026-12-01 items D2/D3/D4/D6/D7/D8/D9/D10 + B15. Each needs a design-decisions ruling before code: D2 prefix the private @std seam names (str_trim precedent) + duplicate diagnostics pointing at the member form; D3 a shared mutable cell[t] (VM already has Object::Cell; needs an F2 revision and a DS3001 note fix - currently it misreports int vars as ~Copyable); D4 retire the config/response/urls demo face (reference.md rows go with it); D6 split Trap::ReentrancyRefused's ten gates into honest variants and stop Debug-printing SlideError in Trap::CallLayout; align bridge unknown-handle mapping with the reactor's net_other; D7 one undo discipline for checker state (the B4 fixes are the symptom); D8 mint type variables as a tagged variant, killing the starts_with('$') checks (linearity/copyable.rs:63, type_of/expect.rs:91); D9 record the comptime/derive complexity-budget clause; D10 LSP signatureHelp, the member-face unification with the checker's selection, positionEncoding negotiation, didChange bounds rejection. B15: thunks.select cannot distinguish an honest timed_out from race expiry; zip's rejection cites the sentinel span std/ambient.ds:1:1.
