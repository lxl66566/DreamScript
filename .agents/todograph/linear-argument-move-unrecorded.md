---
id: linear-argument-move-unrecorded
description: "A consuming call argument records no move: take(r); take(r) and xs.push(r) twice check clean over one ~Copyable binding and the second use reads a spent word"
status: open
priority: 1
type: task
tags: [M2, checker, linearity, correctness]
created_at: 2026-12-03T19:45:00.000000000Z
updated_at: 2026-12-03T19:45:00.000000000Z
---
Pinned by probe on merged main (`68e0e38b`), `ds check` over one `~Copyable` binding used twice as a consuming argument:

```
struct res: ~Copyable { id: int
  deinit { println("res ${self.id} gone") } }

fn take(x: res) -> int { x.id }

fn main() -> int {
  const r = res { id: 1 }
  take(r)
  take(r)
  0
}
```

`ds check` answers clean (exit 0) and `ds run` prints `res 1 gone` once and exits 0: the first call consumes the binding and fires its hook, the second reads the spent word. The same holds at an element slot — `var xs: list[res] = []`, then `xs.push(r)` twice — and the binding spelling is not the trigger: two *bindings* over one move refuse DS3001 correctly (`const a = res { id: 1 }`, `take(a)`, `take(a)`), and a `move` parameter refuses correctly (`fn take(move x: res)`, the same two calls answer DS3001 moved-then-used), so the gap is exactly a by-value argument over a consuming position that is not spelled `move`.

Cause: the linearity walk records a move at the consuming spellings it knows (a `move` parameter's argument, a `var` binding's source, a destructuring element) but not at the argument of an ordinary by-value call whose parameter type is `~Copyable`, and not at a collection element slot that consumes its element (`xs.push(x)`). The lowering already treats both as consuming (`Placement`'s staged move), so the check accepts a program whose second argument is a dead word — a use-after-free the whole linear type discipline exists to refuse.

Next slice: extend the checker's move record to the consuming argument positions — the parameter's declared type solving to a non-`Copyable` set at a by-value call, and the `~Copyable` element slot of a `push`/`insert`/`set` door — then the same walk decides two uses of one binding (DS3001 at the second) and keeps the two-bindings and `move` spellings byte-identical. Sweep every member/native door that consumes its argument (`list.push`, `list.insert`, `map.set`'s value, `chan.send`, `box.set`, `arena.insert`) in the same pass and pin each, plus the accept leg that a genuinely fresh value per call still runs.
