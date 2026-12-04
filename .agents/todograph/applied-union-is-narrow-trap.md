---
id: applied-union-is-narrow-trap
description: An is narrow of a union holding a multi-case generic enum application checks clean and traps at the lowered call
status: open
priority: 2
type: task
tags: [checker, lowering]
created_at: 2026-12-04T11:35:42.833837069Z
updated_at: 2026-12-04T11:35:42.833837069Z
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

The tutorial's applied-union fence therefore teaches the widened match dispatch and the single-case `is` narrow only. Probed 2026-12-04 under a private `DS_CACHE`.
