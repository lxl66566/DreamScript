---
id: linear-argument-move-unrecorded
description: "A consuming call argument records no move: take(r); take(r) and xs.push(r) twice check clean over one ~Copyable binding and the second use reads a spent word"
status: done
priority: 1
type: task
tags: [M2, checker, linearity, correctness]
created_at: 2026-12-03T19:45:00.000000000Z
updated_at: 2026-12-03T21:25:00.000000000Z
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


## Landed (2026-12-04, lane linfix, over main d66788f3)

The consuming doors now record the move at the checker's walk (crates/ds-check/src/linearity/): a converged member call walks its arguments per the member's own signature — the `move` payload spellings (`chan.send`, `chan.send_deadline`, `box.set`, `cell.set`) consume at their spelling, and the claim-spending element doors (`list.push`/`list.insert`/`list.set` element, `map.set` key and value, `arena.insert`) consume when the argument's own words carry a deinit claim (new `ty_claims_deinit` in copyable.rs: a nominal `~Copyable` declaration claims, a tuple claims through a claiming element, a generic application claims through a linear head or a claiming argument, and the shared-word containers `list`/`map`/`box`/`arena`/`chan`/`cell` borrow their object, so a `list[res]` argument stays a borrowing share while a bare `res` argument consumes). A stale `DotRes::Free` resolution re-routes to the member tier when the free fn's first written parameter is a bare nominal head no receiver member names — the chan `send` member was reading the net face's free `send` signature (borrow-mode payload) forever, which is why `ch.send(r)` twice checked clean while `chan_send`'s own `move` spelling refused. Pins (crates/ds-check/tests/linearity.rs, the `DOORS` prelude): the eight door refusals (push, insert, list.set, map value, map key, arena insert, chan send, box set — DS3001 at the second store with the golden note), the accept leg (fresh value per door, one named element stores once and owes no drop), the probe negative (`contains` keeps the borrow), the container-argument and by-value-argument window pins, and the borrowed-window-at-a-door DS3005. Downstream: two ds-lower acceptance pins whose sources pinned the old tolerance (`a_spent_bindings_second_send_stages_no_fact`, `a_spent_binding_constructed_into_a_box_stages_no_fact`) rewrote in place as check-refusal pins (`..._refuses_at_the_check`) — the no-second-fact staging is unreachable for the send/store doors once the check refuses. Suites: ds-check 601 passed, ds-lower plus ds-corpus-path 990 passed/1 skipped, `clippy -p ds-check -p ds-lower --all-targets -D warnings` clean, fmt + tombi fmt clean. NOT landed, deliberately: the card's by-value argument leg (a plain parameter whose type solves to a non-`Copyable` set consuming at a free call). It contradicts the shipped window discipline — the DS3005 escape family pins `fn id(h: handle) -> handle` as a borrowed window, `consume_mode_parameter_left_live_drops_at_the_body_end` pins that borrowing uses of a parameter never move, and the `share_handle` pins treat a borrow-mode parameter over a `~Copyable` as a reusable window — and the card's runtime narrative does not reproduce: probed with prints around the calls, the hook fires once at the owner's scope end (the staging dups a live source, one claim, no spent word), so the argument leg stays as the shipped window discipline, now pinned by `a_by_value_resource_argument_keeps_its_window`; the door leg was the real soundness hole (the lowerer's `hook_live` spends the claim at the first store, so a second store of one binding armed nothing — the runtime gate `claim_armed` was the only enforcement, per the item 76-4 residual note).
