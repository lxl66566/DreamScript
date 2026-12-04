---
id: applied-union-is-narrow-trap
description: An is narrow of a union holding a multi-case generic enum application checks clean and traps at the lowered call
status: done
priority: 2
type: task
tags: [checker, lowering]
assignee: lane-unionnarrow
created_at: 2026-12-04T11:35:42.833837069Z
updated_at: 2026-12-04T12:20:00.000000000Z
done_at: 2026-12-04T12:20:00.000000000Z
---
An `is` narrow of a union holding a multi-case generic enum application checks clean and traps at the lowered call.

```ts
tag other
enum outer[t] { foo(t), bar }

fn narrow(x: outer[int] | other) -> int {
  if x is outer[int] {
    match x { foo(n) => n, bar => 0 }
  } else {
    7
  }
}

println("${narrow(foo(1))} ${narrow(other)}")
```

`ds check` answers clean and `ds run` traps `slot 6 holds a tag word where an i64 word is required` at `narrow(foo(1))`. The same match over the union parameter without the `is` narrow runs, and a single-case application's narrow out of a wider union runs, so the gap is the multi-case application's union layout behind an `is` binder.

Owned site: the lowering's binder-use place. A binder declared over a wider union kept that union's base word while the narrowed checked type's own tag word starts at the application member's region word, so the arm's dispatch tested the wide union's tag against the case atom and the payload binder read the application's tag word as the case's payload. `narrowed_use_place` (crates/ds-lower/src/func/place.rs) now re-bases such a use onto the member's region span, and `path_value` routes every binder read through it.

Landed 2026-12-04 (lane-unionnarrow): the probe answers `1 7`. Pins in `crates/ds-lower/tests/applied_union_read_e2e.rs`: the probe, a wrong-case arm sliding to the matching one, and the single-case narrow staying green (`a_single_case_applications_narrow_keeps_its_layout`). The tutorial's applied-union fence now teaches the multi-case narrow (golden re-pinned). No checker change and no retired refusal in either crate's tests: the check was green before and after.
