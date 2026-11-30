---
id: impl-trait-alias-producer-facts
description: "The producer-side member_facts trait resolution does not follow type aliases: a producer's alias-spelled impl crosses no member fact"
status: done
priority: 3
type: task
tags: [M7, S, correctness]
assignee: lane-impl-trait-alias
created_at: 2026-11-29T14:37:08.321352633Z
updated_at: 2026-11-30T19:28:36.720041584Z
done_at: 2026-11-30T19:28:36.720041584Z
---
Found 2026-11-29 by lane r2w while fixing impl-trait-alias: the consumer-side obligations walk and instance declaration now follow a type alias to the underlying trait's def (`decls::resolve_trait_def`), but the producer-side impl-row collection (`crates/ds-check/src/import.rs` member_facts, the lookup_type/foreign_type_def hop around the impl trait_ref) still reads the raw name. A producer package whose own impl spells its trait through a local alias therefore declares its instance locally yet crosses no member fact row — a consumer of that package refuses DS2013 at the impl's dispatched members. Fix shape: route that site through the same `resolve_trait_def`. Same family: an impl over a non-trait head (`impl int for float`) is today a silent no-op both directly and through an alias — if that ever becomes a loud refusal, it lands at the impl item's own door.