---
id: tier2-span-ref-claims
description: "Span-answer compiled pages release fresh Ref claims twice: reference-N traps and rc underflow kill 5 corpus items under --tier2"
status: open
priority: 1
type: task
tags: [jit, tier2]
created_at: 2026-12-13T20:54:32.768956772Z
updated_at: 2026-12-13T20:54:40.135612842Z
---
lane r18seam finding, 2026-12-14, against the tier2-seam-overlay-facts fix (masked on main by the word1.rs:330/678 crashes, reached once the span seam decode answers). Faces: trap 'reference N names no heap object' inside compiled std json walker chains (json_member, json_word, json_object_body, the ambient parse_json wrapper), and panic 'attempt to subtract with overflow' at crates/ds-rt/src/heap.rs:326 rc_dec_count (count underflow, a dec past zero) on real_format_convert's seeded leg. Evidence: json_derive_roundtrip.ds, json_width_roundtrip.ds, real_rest_fetcher.ds, real_url_router.ds, real_format_convert.ds seeded root under --tier2; refusing span answers at the seam's plain-call arm (facts.words > 1 falls to interpreted) silences all five, so the trigger is the span-answer crossing itself. The words the seam decodes are the facts row's own spellings (pinned), the CALL arm's placement is tier 1's own Word::Slot write, so the divergence sits in the compiled span-answer page's claim/canonical discipline: the ret-transferred words' count-move placement or the page-to-page span window's Ref handoffs releasing claims the interpreted RETSPAN runs once. Accept: contract-level claim accounting (tier 1 and the compiled page release exactly the same claims per span answer), pins for a fresh-object span shape, the five items byte-identical under --tier2.