---
id: derive-empty-list-ruling
description: An empty derive list (`#[derive]`, `#[derive()]`) is accepted and silently dropped; decide legal no-op versus a refusal naming the ruled set
status: done
priority: 3
type: decision
tags: [derive, surface, decision]
assignee: lane-derive-empty
created_at: 2026-12-05T23:10:00Z
updated_at: 2026-12-05T22:20:59.228375201Z
done_at: 2026-12-05T22:20:59.228375201Z
---
Found 2026-12-05 (lane r5-metaudit). `#[derive]` and `#[derive()]` both parse, expand to nothing, and report no diagnostic: `expand_item` keeps exactly the arguments that refused, so a derive attribute with no arguments leaves the tree at `crates/ds-meta/src/derive.rs:292` with nothing to push, and the attribute disappears silently. The crate's own boundary statement is "a derive attribute the admitted set has not implemented refuses at the CHECKER with a structured diagnostic naming it — never a silent drop" (`crates/ds-lower/tests/derive_refusal.rs:1`), so an empty list is the one spelling that reaches the expansion and drops without a word; `crates/ds-meta/tests/expansion_identity.rs:19` already carries `#[derive()]` as a fixed-point case but asserts nothing about its diagnostics.

Ruling needed: either an empty list is a legal no-op (Rust accepts `#[derive()]`; record it in the tutorial's derive paragraph and leave the code) or it refuses with the existing vocabulary diagnostic (`derive.rs`'s `unknown` note already prints `RULED_SET`; a dedicated message would say the list names nothing). The refusal is the smaller change but changes accepted source; a no-op keeps the silence. `has_expansion` still counts the attribute (`derive.rs` gate), so an empty list costs one expansion pass per tree and nothing else.

Machine ruling (2026-12-06): refusal, not a no-op. A derive attribute that names nothing is a spelling error: the author wrote an attribute whose entire effect is absent, and the language's charter prefers a compile-time refusal over a silent no-op. Machine-made, 2026-12-06.

Landed (2026-12-06, lane derive-empty): `expand_item` refuses both spellings — `#[derive]` bare and `#[derive()]` — at the attribute's own span and consumes the attribute whole (nothing to keep, so the expansion fixed point holds and the refusal reports exactly once). No existing code fit the attribute-shape class (DS2025 names an argument, DS2028 names the item kind, DS2038 the `#[default]` annotation), so DS2063 `DeriveEmptyList` was minted in the registry, the code-table snapshot updated, and `docs/en/errors.md` regenerated via `ds doc --errors`. Pins: `expansion_identity::an_empty_list_refuses_at_the_attribute` (both spellings, code, attribute-exact primary span, nothing kept, no re-report), `derive_refusal::an_empty_derive_list_refuses_at_the_attribute` (boundary honesty through `analyze`), and the fixed-point test pins the once-only report. Fuzz and corpus seams feed no empty lists (`exec_gen` emits only named families), so they stay green.
