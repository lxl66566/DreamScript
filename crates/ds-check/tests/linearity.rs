//! Focused affine-pass tests: the move/borrow rules at each
//! consuming position, join and loop-back-edge semantics, deinit
//! well-formedness, and the exact two-span golden render.

use std::fmt::Write as _;

use ds_check::linearity;
use ds_diag::{Diagnostic, Files};
use ds_parse::parse;

/// Parses `source` alone and runs both passes over it.
fn check(source: &str) -> (ds_check::Checked, ds_check::Linearity) {
    let mut files = Files::new();
    let file = files.add_source("t.ds", source);
    let asts = [parse(&files, file).unwrap_or_else(|d| panic!("parse failed: {d:?}"))];
    linearity::check(&files, &asts)
}

/// The shared vocabulary of the linear cases.
const PRELUDE: &str = concat!(
    "pub tag int\n",
    "pub tag string\n",
    "pub tag bool\n",
    "pub trait Copyable { }\n",
    "pub struct handle: ~Copyable {\n",
    "  fd: int\n",
    "  deinit { drop_handle(self.fd) }\n",
    "}\n",
    "pub extern fn open_handle (p: string) -> handle\n",
    "pub extern fn drop_handle (fd: int) -> ()\n",
    "pub extern fn take_handle (move h: handle) -> int\n",
    "pub extern fn share_handle (h: handle) -> int\n",
    "pub extern fn window_handle (h: mut handle) -> int\n",
);

fn case(body: &str) -> (ds_check::Checked, ds_check::Linearity) {
    check(&format!(
        "{PRELUDE}fn go(p: string) -> int {{\n{body}\n}}\n"
    ))
}

fn expect_one(lin: &ds_check::Linearity) -> &Diagnostic {
    let [only] = lin.diags.as_slice() else {
        panic!("expected exactly one diagnostic, got {:#?}", lin.diags);
    };
    only
}

#[test]
fn moved_then_used_renders_the_two_span_golden() {
    let body = concat!(
        "pub fn go(p: string) -> int {\n",
        "  const h = open_handle(p)\n",
        "  take_handle(h)\n",
        "  take_handle(h)\n",
        "  0\n",
        "}\n",
    );
    let source = format!("{PRELUDE}{body}");
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `h` is no longer usable");
    assert_eq!(diag.labels.len(), 2);
    assert_eq!(diag.labels[0].label, "moved here");
    assert_eq!(diag.labels[1].label, "used again here after move");
    assert_eq!(diag.notes, ["`h` is `~Copyable` and was consumed"]);

    // The render matches the registry's golden shape exactly.
    let mut files = Files::new();
    files.add_source("t.ds", &source);
    let expected = "error[DS3001]: value `h` is no longer usable
 --> t.ds:17:15
   |
17 |   take_handle(h)
   |               ^ used again here after move
   |
16 |   take_handle(h)
   |               - moved here
   |
   = note: `h` is `~Copyable` and was consumed
";
    assert_eq!(ds_diag::render::human(diag, &files), expected);
}

#[test]
fn a_captured_copyable_var_notes_the_capture() {
    // The only way a Copyable value's binding dies is a body's capture of
    // the `var`: the note names the capture, never a false `~Copyable`
    // claim over a type that copies.
    let body = concat!(
        "pub fn go(p: string) -> int {\n",
        "  var x = 5\n",
        "  const f = () => x\n",
        "  if x == 5 {\n",
        "    f()\n",
        "  } else {\n",
        "    0\n",
        "  }\n",
        "}\n",
    );
    let source = format!("{PRELUDE}{body}");
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `x` is no longer usable");
    assert_eq!(diag.notes, [
        "`x` is a `var` a body captured; its value moved into that body"
    ]);
}

#[test]
fn two_lambdas_capturing_one_int_var_note_the_capture() {
    // The first capture kills the binding and every later capture reads
    // the dead state: every report names the capture, never a `~Copyable`
    // claim over a type that copies.
    let (checked, lin) = case(concat!(
        "  var x = 5\n",
        "  const f = () => x\n",
        "  const g = () => x + 1\n",
        "  f() + g()\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `x` is no longer usable");
    assert_eq!(diag.notes, [
        "`x` is a `var` a body captured; its value moved into that body"
    ]);
}

#[test]
fn copyable_bindings_reuse_freely() {
    // `int` and `string` are tags, and tags copy: two consuming calls on
    // one binding are two copies, and no drop is owed.
    let source = format!(
        "{PRELUDE}fn go(p: string) -> int {{\n  var n = share_handle(open_handle(p))\n  n += \
         share_handle(open_handle(p))\n  take_handle(open_handle(p))\n  n\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert!(checked.diags.iter().all(|d| d.code.as_str() != "DS3001"));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert!(lin.drops.is_empty(), "copyable bindings owe no drop");
}

#[test]
fn a_bare_ident_hole_is_a_consuming_use() {
    // `$h` is a value use like `${h}`: reading a moved binding through a
    // hole reports the same moved-then-used diagnostic
    let (checked, lin) = case(concat!(
        "  const h = open_handle(p)\n",
        "  take_handle(h)\n",
        "  const s = \"v=$h\"\n",
        "  0\n",
    ));
    assert!(checked.diags.iter().all(|d| d.code.as_str() == "DS2001"));
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `h` is no longer usable");
}

#[test]
fn mut_windows_do_not_consume_the_caller_binding() {
    // Borrow and `mut` are call-scoped windows; the caller keeps its
    // value, so the same binding can window again in every iteration.
    let (_, lin) = case(concat!(
        "  const h = open_handle(p)\n",
        "  var n = 0\n",
        "  while n < 3 {\n",
        "    n += window_handle(h)\n",
        "    n += share_handle(h)\n",
        "  }\n",
        "  n\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert_eq!(lin.moves.len(), 0, "windows never move");
    // h still dies live at scope end: the deinit site.
    assert_eq!(lin.drops.len(), 1);
}

#[test]
fn consume_mode_parameter_used_twice_inside_its_body() {
    let (_, lin) = case(concat!(
        "  const f = (move h: handle) -> int {\n",
        "    take_handle(h)\n",
        "    take_handle(h)\n",
        "  }\n",
        "  f(open_handle(p))\n",
    ));
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
}

#[test]
fn lambda_capture_moves_the_binding() {
    let (_, lin) = case(concat!(
        "  const h = open_handle(p)\n",
        "  const peek = () => h.fd\n",
        "  take_handle(h)\n",
        "  0\n",
    ));
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `h` is no longer usable");
}

#[test]
fn var_reassignment_reinitializes_and_drops_the_replaced_value() {
    let (_, lin) = case(concat!(
        "  var h = open_handle(p)\n",
        "  take_handle(h)\n",
        "  h = open_handle(p)\n",
        "  h = open_handle(p)\n",
        "  take_handle(h)\n",
        "  0\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    // The first reassignment re-initializes a dead binding: no drop. The
    // second replaces a live value: the death is the assignment itself.
    assert_eq!(lin.moves.len(), 2, "{:#?}", lin.moves);
    assert_eq!(lin.drops.len(), 1, "{:#?}", lin.drops);
}

#[test]
fn a_move_in_one_branch_kills_the_binding_after_the_join() {
    let (_, lin) = case(concat!(
        "  const h = open_handle(p)\n",
        "  const r = if h.fd > 0 {\n",
        "    take_handle(h)\n",
        "    1\n",
        "  } else {\n",
        "    2\n",
        "  }\n",
        "  share_handle(h)\n",
        "  r\n",
    ));
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
}

#[test]
fn a_move_in_a_diverging_branch_leaves_the_join_live() {
    let (_, lin) = case(concat!(
        "  const h = open_handle(p)\n",
        "  const r = if h.fd > 0 {\n",
        "    take_handle(h)\n",
        "    return 1\n",
        "  } else {\n",
        "    0\n",
        "  }\n",
        "  share_handle(h)\n",
        "  r\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    // The then path exits; only the else path reaches the join, where h
    // is still live and dies at scope end.
    assert_eq!(lin.drops.len(), 1);
}

#[test]
fn a_move_inside_a_loop_reports_the_re_executing_path() {
    let (_, lin) = case(concat!(
        "  const h = open_handle(p)\n",
        "  var n = 0\n",
        "  while n < 3 {\n",
        "    take_handle(h)\n",
        "    n += 1\n",
        "  }\n",
        "  n\n",
    ));
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(
        diag.message,
        "value `h` is moved again on a re-executing path"
    );
    assert_eq!(diag.labels.len(), 1, "the loop move names its own site");
}

#[test]
fn a_move_inside_a_for_body_reports_the_re_executing_path() {
    let source = format!(
        "{PRELUDE}struct list[t]\nextern fn single (v: int) -> list[int]\nfn go(p: string) -> int \
         {{\nconst h = open_handle(p)\nvar n = 0\nfor x in single(3) {{\ntake_handle(h)\nn += \
         x\n}}\nn\n
}}\n"
    );
    let (_, lin) = check(&source);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(
        diag.message,
        "value `h` is moved again on a re-executing path"
    );
}

#[test]
fn a_reinitialized_var_in_a_loop_reexecutes_cleanly() {
    let (_, lin) = case(concat!(
        "  var n = 0\n",
        "  while n < 3 {\n",
        "    var h = open_handle(p)\n",
        "    take_handle(h)\n",
        "    n += 1\n",
        "  }\n",
        "  n\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
}

#[test]
fn an_outer_var_re_initialized_in_a_loop_reexecutes_cleanly() {
    // The audit round's re-executed body runs whole: the store at the
    // body's head re-initializes the binding for the consuming use that
    // follows it, in the while loop and the for loop alike.
    let (_, lin) = case(concat!(
        "  var h = open_handle(p)\n",
        "  var n = 0\n",
        "  while n < 3 {\n",
        "    h = open_handle(p)\n",
        "    take_handle(h)\n",
        "    n += 1\n",
        "  }\n",
        "  n\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    let source = format!(
            "{PRELUDE}struct list[t]\nextern fn single (v: int) -> list[int]\nfn go(p: string) -> \
             int          {{\nvar h = open_handle(p)\nvar n = 0\nfor x in single(3) {{\nh = \
             open_handle(p)\ntake_handle(h)\nn          += x\n}}\nn\n}}\n"
        );
    let (_, lin) = check(&source);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
}

#[test]
fn an_outer_var_re_initialized_in_a_loop_stays_dead_after_it() {
    // The body may never run, so the merged post-loop state keeps the
    // move the body's walk recorded, and the audit pass's own store
    // writes are discarded with its snapshot.
    let (_, lin) = case(concat!(
        "  var h = open_handle(p)\n",
        "  var n = 0\n",
        "  while n < 3 {\n",
        "    h = open_handle(p)\n",
        "    take_handle(h)\n",
        "    n += 1\n",
        "  }\n",
        "  take_handle(h)\n",
        "  n\n",
    ));
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `h` is no longer usable");
}

#[test]
fn deinit_on_a_copyable_struct_is_ill_formed_and_twice_is_rejected() {
    let source = concat!(
        "pub tag int\n",
        "pub trait Copyable { }\n",
        "pub struct a {\n",
        "  x: int\n",
        "  deinit { drop_int(self.x) }\n",
        "}\n",
        "pub struct b: ~Copyable {\n",
        "  x: int\n",
        "  deinit { drop_int(self.x) }\n",
        "  deinit { drop_int(self.x) }\n",
        "}\n",
        "pub extern fn drop_int (x: int) -> ()\n",
    );
    let (checked, _) = check(source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let mut files = Files::new();
    let file = files.add_source("t.ds", source);
    let asts = [parse(&files, file).unwrap()];
    let (_, lin) = linearity::check(&files, &asts);
    // `a` carries one deinit outside `~Copyable`; `b`'s second deinit
    // breaks the at-most-one rule.
    assert_eq!(lin.diags.len(), 2, "{:#?}", lin.diags);
    assert!(
        lin.diags.iter().any(|d| d.code.as_str() == "DS3004"
            && d.message == "deinit is restricted to `~Copyable` types")
    );
    assert!(
        lin.diags.iter().any(|d| d.code.as_str() == "DS3004"
            && d.message == "a struct declares at most one `deinit`")
    );
}

#[test]
fn a_struct_with_a_linear_field_is_itself_linear() {
    let source = format!(
        "{PRELUDE}struct wrapper {{
  h: handle
}}
fn go(p: string) -> int {{
  const w = wrapper {{ h: open_handle(p) }}
  take_wrapper(w)
  take_wrapper(w)
  0
}}
extern fn take_wrapper (move w: wrapper) -> int
"
    );
    let (_, lin) = check(&source);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `w` is no longer usable");
}

#[test]
fn linear_generic_parameter_flows_from_the_marker_bound() {
    let source = concat!(
        "pub tag int\n",
        "pub trait Copyable { }\n",
        "pub extern fn take[t] (move x: t) -> int\n",
        "pub fn go[t: ~Copyable](move x: t) -> int {\n",
        "  take(x)\n",
        "  take(x)\n",
        "}\n",
    );
    let (_, lin) = check(source);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `x` is no longer usable");
}

#[test]
fn a_copyable_generic_parameter_flows_from_the_default() {
    let source = concat!(
        "pub tag int\n",
        "pub fn go[t](x: t) -> int {\n",
        "  take(x)\n",
        "  take(x)\n",
        "}\n",
        "pub extern fn take[t] (move x: t) -> int\n",
    );
    let (_, lin) = check(source);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
}

#[test]
fn tuple_elements_consume_and_the_second_use_of_one_binding_fails() {
    let (_, lin) = case(concat!(
        "  const h = open_handle(p)\n",
        "  const pair = (h, h)\n",
        "  0\n",
    ));
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
}

#[test]
fn structural_equality_and_is_borrow_their_operands() {
    let (_, lin) = case(concat!(
        "  const h = open_handle(p)\n",
        "  const same = h == open_handle(p)\n",
        "  const what = h is handle\n",
        "  take_handle(h)\n",
        "  0\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert_eq!(lin.moves.len(), 1, "only the final take moves");
}

#[test]
fn a_top_level_linear_definition_consumed_twice_across_items() {
    let source = format!(
        "{PRELUDE}const h = open_handle(\"a\")\nfn first() -> int {{ take_handle(h) }}\nfn \
         second() -> int {{ take_handle(h) }}\n"
    );
    let (_, lin) = check(&source);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `h` is no longer usable");
}

#[test]
fn last_use_positions_report_borrowed_and_consuming_final_uses() {
    let (_, lin) = case(concat!(
        "  const h = open_handle(p)\n",
        "  share_handle(h)\n",
        "  take_handle(h)\n",
        "  0\n",
    ));
    assert_eq!(lin.moves.len(), 1);
    let moved = &lin.moves[0];
    // h, p, and the prelude deinit's `self` (its body walks like a
    // borrowed receiver's) each record a last use
    assert_eq!(
        lin.last_uses.len(),
        3,
        "h, p, and the deinit's self record last uses"
    );
    let h_use = lin
        .last_uses
        .iter()
        .find(|u| !u.borrowed)
        .expect("h's final use is the consuming one");
    assert_eq!(h_use.at, moved.at, "the consuming use is the last use");
    assert!(lin.last_uses.iter().any(|u| u.borrowed), "p borrows");
}

// ---- consume-mode parameters ---------------------------------------------------

#[test]
fn consume_mode_parameter_double_consume_renders_the_two_span_golden() {
    // A `move` parameter is an initialized-affine binding of the entry
    // state: the first consuming call moves it, the second is a
    // use-after-move with the same golden as locals.
    let source = format!(
        "{PRELUDE}fn twice(move h: handle) -> int {{\n  take_handle(h)\n  take_handle(h)\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `h` is no longer usable");
    assert_eq!(diag.labels.len(), 2);
    assert_eq!(diag.labels[0].label, "moved here");
    assert_eq!(diag.labels[1].label, "used again here after move");
    assert_eq!(diag.notes, ["`h` is `~Copyable` and was consumed"]);
    assert_eq!(lin.moves.len(), 1, "only the first call is a move");

    let mut files = Files::new();
    files.add_source("t.ds", &source);
    let expected = "error[DS3001]: value `h` is no longer usable
 --> t.ds:16:15
   |
16 |   take_handle(h)
   |               ^ used again here after move
   |
15 |   take_handle(h)
   |               - moved here
   |
   = note: `h` is `~Copyable` and was consumed
";
    assert_eq!(ds_diag::render::human(diag, &files), expected);
}

#[test]
fn consume_mode_parameter_moved_once_owes_no_drop() {
    // The consuming call transfers the parameter's deinit responsibility,
    // so the function end records neither a move nor a drop.
    let (_, lin) = case(concat!(
        "  const twice = (move h: handle) -> int {\n",
        "    take_handle(h)\n",
        "    0\n",
        "  }\n",
        "  twice(open_handle(p))\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert_eq!(lin.moves.len(), 1);
    assert!(lin.drops.is_empty(), "the consumed parameter owes no drop");
}

#[test]
fn consume_mode_parameter_left_live_drops_at_the_body_end() {
    let (_, lin) = case(concat!(
        "  const peek = (move h: handle) -> int {\n",
        "    share_handle(h)\n",
        "  }\n",
        "  peek(open_handle(p))\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert!(
        lin.moves.is_empty(),
        "borrowing uses of the parameter never move"
    );
    assert_eq!(
        lin.drops.len(),
        1,
        "the live owned parameter dies at scope end"
    );
}

#[test]
fn borrow_mode_parameter_escaping_a_consuming_call_rejects() {
    // A borrow-mode parameter is a caller-retained window, so a consuming
    // call-argument use would hand out an ownership the window does not
    // hold — a double deinit at runtime. Each consuming call
    // reports the escape; the binding itself never moves and owes no
    // drop, the window's end is not its death.
    let (_, lin) = case(concat!(
        "  const twice = (h: handle) -> int {\n",
        "    take_handle(h)\n",
        "    take_handle(h)\n",
        "    0\n",
        "  }\n",
        "  twice(open_handle(p))\n",
    ));
    assert_eq!(lin.diags.len(), 2, "{:#?}", lin.diags);
    assert!(
        lin.diags.iter().all(|d| d.code.as_str() == "DS3005"
            && d.message
                == "value `h` is borrowed for this call; a `~Copyable` value cannot escape its \
                    window"),
        "{:#?}",
        lin.diags
    );
    assert!(lin.moves.is_empty(), "windows never move");
    assert!(
        lin.drops.is_empty(),
        "the caller retains the value, so the callee owes no drop"
    );
}

#[test]
fn a_borrowed_linear_parameter_cannot_escape_by_return() {
    // The window's value is the caller's; returning it hands the caller
    // a second ownership of one `~Copyable` value — a double deinit at
    // runtime — so the escape rejects at the return.
    let source = format!("{PRELUDE}fn id(h: handle) -> handle {{ h }}\n");
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
    assert_eq!(
        diag.message,
        "value `h` is borrowed for this call; a `~Copyable` value cannot escape its window"
    );
    assert_eq!(diag.labels.len(), 2, "the escape is a two-span shape");
    assert_eq!(diag.labels[0].label, "escape of a borrowed value");
    assert_eq!(diag.labels[1].label, "borrowed here");
}

#[test]
fn a_borrowed_linear_parameter_capture_stays_clean_at_the_checker() {
    // A capture of a borrowed `~Copyable` window is not an escape here:
    // the deinit-carrying-capture channel is the lowerer's DS4009
    // refusal (pinned in ds-lower's deinit suite, the closure object's
    // death dispatching no hook), so the walk stays silent and the
    // window never moves.
    let (checked, lin) = case(concat!(
        "  const peek = (h: handle) -> int {\n",
        "    const f = () => share_handle(h)\n",
        "    f()\n",
        "  }\n",
        "  peek(open_handle(p))\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert!(lin.moves.is_empty(), "windows never move");
}

#[test]
fn a_channel_handle_copies_whatever_payload_it_carries() {
    // The ambient's `chan` names a shared heap object, so the handle's one
    // `Ref` word copies whatever payload class it carries: a captured
    // `chan[handle]` sends and receives inside one child. The value
    // containers keep the container rule over the same class — a captured
    // `list[handle]` is linear and its second use refuses.
    let source = format!(
        "{PRELUDE}{}",
        concat!(
            "pub struct chan[t]\n",
            "impl[t] chan[t] {\n",
            "  fn send (self, move x: t) -> ()\n",
            "  fn recv (self) -> t\n",
            "}\n",
            "fn go(p: string) -> int {\n",
            "  const ch = chan[handle](1)\n",
            "  nursery {\n",
            "    spawn {\n",
            "      ch.send(open_handle(p))\n",
            "      take_handle(ch.recv())\n",
            "      0\n",
            "    }\n",
            "  }\n",
            "  0\n",
            "}\n",
        )
    );
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "the handle copies: {:#?}", lin.diags);
    assert!(lin.moves.is_empty(), "the capture never moves the handle");

    let source = format!(
        "{PRELUDE}{}",
        concat!(
            "pub struct list[t]\n",
            "pub extern fn list_len[t] (xs: list[t]) -> int\n",
            "fn go(p: string) -> int {\n",
            "  const xs = list[handle]()\n",
            "  nursery {\n",
            "    spawn {\n",
            "      list_len(xs)\n",
            "      list_len(xs)\n",
            "      0\n",
            "    }\n",
            "  }\n",
            "  0\n",
            "}\n",
        )
    );
    let (_, lin) = check(&source);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
}

#[test]
fn a_borrowed_linear_parameter_cannot_escape_into_a_literal() {
    // A struct-literal field (here through punning) consumes its value:
    // storing the window's value out is the same transfer.
    let source = format!(
        "{PRELUDE}struct holder {{\n  h: handle\n}}\nfn boxed(h: handle) -> holder {{\n  holder \
         {{ h }}\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
}

#[test]
fn a_mut_window_parameter_cannot_escape_either() {
    // The `mut` window is as call-scoped as the borrow: its value cannot
    // leave the call.
    let (_, lin) = case(concat!(
        "  const use = (h: mut handle) -> int {\n",
        "    take_handle(h)\n",
        "    0\n",
        "  }\n",
        "  use(open_handle(p))\n",
    ));
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
}

#[test]
fn copyable_window_parameters_flow_out_freely() {
    // Copyability is the dividing line: a copyable parameter's value
    // copies out of every consuming position, so returning it and
    // feeding it to a consuming call stay clean.
    let source = concat!(
        "pub tag int\n",
        "pub tag string\n",
        "pub trait Copyable { }\n",
        "pub fn id(s: string) -> string { s }\n",
        "pub extern fn coll_len (s: string) -> int\n",
        "pub fn both(s: string) -> int { coll_len(s) + coll_len(s) }\n",
    );
    let (checked, lin) = check(source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
}

#[test]
fn a_borrow_use_after_a_consume_of_a_parameter_fires() {
    let (_, lin) = case(concat!(
        "  const twice = (move h: handle) -> int {\n",
        "    take_handle(h)\n",
        "    share_handle(h)\n",
        "    0\n",
        "  }\n",
        "  twice(open_handle(p))\n",
    ));
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `h` is no longer usable");
}

#[test]
fn a_parameter_captured_by_a_lambda_is_moved_before_its_body_use() {
    // The capture at the lambda's use of the parameter is the move;
    // the body's later consuming use reads the dead binding.
    let (_, lin) = case(concat!(
        "  const twice = (move h: handle) -> int {\n",
        "    const peek = () => take_handle(h)\n",
        "    take_handle(h)\n",
        "    0\n",
        "  }\n",
        "  twice(open_handle(p))\n",
    ));
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
}

#[test]
fn a_parameter_used_by_a_spawn_body_is_moved_before_its_body_use() {
    let (_, lin) = case(concat!(
        "  const twice = (move h: handle) -> int {\n",
        "    spawn { take_handle(h) }\n",
        "    take_handle(h)\n",
        "    0\n",
        "  }\n",
        "  twice(open_handle(p))\n",
    ));
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
}

#[test]
fn every_match_arm_moving_a_parameter_kills_it_for_the_tail_use() {
    // Each arm runs once, so its own move is fine; the join keeps the
    // binding dead, and the use after the match is a use-after-move.
    let (_, lin) = case(concat!(
        "  const twice = (move h: handle, k: int) -> int {\n",
        "    match k {\n",
        "      0 => {\n        take_handle(h)\n        1\n      },\n",
        "      _ => {\n        take_handle(h)\n        2\n      },\n",
        "    }\n",
        "    h.fd\n",
        "  }\n",
        "  twice(open_handle(p), 0)\n",
    ));
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `h` is no longer usable");
}

#[test]
fn every_match_arm_moving_a_parameter_once_passes_without_a_tail_use() {
    let (_, lin) = case(concat!(
        "  const twice = (move h: handle, k: int) -> int {\n",
        "    match k {\n",
        "      0 => {\n        take_handle(h)\n        1\n      },\n",
        "      _ => {\n        take_handle(h)\n        2\n      },\n",
        "    }\n",
        "  }\n",
        "  twice(open_handle(p), 0)\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert_eq!(lin.moves.len(), 2, "each arm's call is one move");
    assert!(lin.drops.is_empty(), "the consumed parameter owes no drop");
}

// ---- field projections and destructuring re-binds ---------------------------------

#[test]
fn projecting_a_linear_field_kills_the_receiver_binding() {
    // `const inner = w.h` transfers w; a later projection reads the dead
    // receiver, not just the extracted field.
    let source = format!(
        "{PRELUDE}struct holder {{
  h: handle
}}
extern fn open_holder (p: string) -> holder
fn go(p: string) -> int {{
  const w = open_holder(p)
  const inner = w.h
  take_handle(inner)
  take_handle(w.h)
  0
}}
"
    );
    let (_, lin) = check(&source);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `w` is no longer usable");
    assert_eq!(
        lin.moves.len(),
        2,
        "w.h projects out twice: first is a move"
    );
}

#[test]
fn projecting_a_copyable_field_keeps_the_receiver_usable() {
    let (_, lin) = case(concat!(
        "  const h = open_handle(p)\n",
        "  const fd = h.fd\n",
        "  take_handle(h)\n",
        "  fd\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert_eq!(lin.moves.len(), 1, "only the consuming call moves h");
}

#[test]
fn destructuring_after_a_projection_move_fires_on_the_source() {
    let source = format!(
        "{PRELUDE}struct pair {{
  a: handle
  b: handle
}}
extern fn open_pair (p: string) -> pair
fn go(p: string) -> int {{
  const q = open_pair(p)
  take_handle(q.a)
  const pair {{ a, b }} = q
  take_handle(b)
  0
}}
"
    );
    let (_, lin) = check(&source);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `q` is no longer usable");
}

#[test]
fn destructuring_moves_the_source_into_its_pattern_binders() {
    let source = format!(
        "{PRELUDE}struct pair {{
  a: handle
  b: handle
}}
extern fn open_pair (p: string) -> pair
fn go(p: string) -> int {{
  const q = open_pair(p)
  const pair {{ a, b }} = q
  take_handle(a)
  take_handle(b)
  0
}}
"
    );
    let (_, lin) = check(&source);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    // The destructure moves q; each field binder is consumed once, so no
    // drop is owed at scope end.
    assert_eq!(lin.moves.len(), 3, "q into the pattern, a and b out");
    assert!(lin.drops.is_empty(), "every moved-out binder was consumed");
}

#[test]
fn a_lambda_parameter_is_a_local_not_a_capture_of_itself() {
    // Parameters bind inside the lambda's capture boundary, so a
    // borrowing use followed by a consuming use of one `move` parameter
    // is clean, and the parameter left live dies at the body end.
    let (_, lin) = case(concat!(
        "  const use = (move h: handle) -> int {\n",
        "    share_handle(h)\n",
        "    take_handle(h)\n",
        "    0\n",
        "  }\n",
        "  use(open_handle(p))\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert_eq!(lin.moves.len(), 1, "only the consuming call moves h");
    assert!(lin.drops.is_empty(), "the consumed parameter owes no drop");

    let (_, lin) = case(concat!(
        "  const peek = (move h: handle) -> int {\n",
        "    share_handle(h)\n",
        "  }\n",
        "  peek(open_handle(p))\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert!(
        lin.moves.is_empty(),
        "a borrowing use of the parameter never moves"
    );
    assert_eq!(lin.drops.len(), 1, "a live parameter dies at the body end");
}

#[test]
fn a_parameter_still_captures_across_nested_lambdas() {
    // The capture rule keeps its outer direction: an fn parameter moved
    // into the body of a lambda inside a lambda is one capture move.
    let (_, lin) = case(concat!(
        "  const twice = (move h: handle) -> int {\n",
        "    const g = () => () => take_handle(h)\n",
        "    0\n",
        "  }\n",
        "  twice(open_handle(p))\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert_eq!(lin.moves.len(), 1, "the innermost body use is the capture");
}

#[test]
fn calling_a_consumed_capture_closure_twice_is_currently_unaudited() {
    // Closure call cardinality is an open surface decision (an Fn-vs-once
    // contract): the body walks once at its source position, so the
    // capture move happens there and re-executing the body through a
    // second call is unaudited. This pins that behavior; the decision
    // lands as a diff against it, not as a discovery.
    let (checked, lin) = case(concat!(
        "  const h = open_handle(p)\n",
        "  const c = (x: int) -> int { take_handle(h) }\n",
        "  c(0)\n",
        "  c(0)\n",
        "  0\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert_eq!(
        lin.moves.len(),
        1,
        "the capture moves once, at the lambda body"
    );
    assert!(
        lin.drops.is_empty(),
        "the captured binding is dead, not dropped"
    );
}

#[test]
fn cross_file_top_level_consumption_is_order_independent() {
    // A body in file A reading file B's plain top-level binding: the
    // read refuses at the value-use door whichever file walks first —
    // the refusal is order-independent because every file's top-levels
    // collect before any body walks. The initializer surface (where the
    // const plan evaluates) keeps its own order pin in the corpus's
    // toplevel_consumption gate.
    let order_independent_refusal = |files: &Files, asts: &[ds_parse::Ast]| {
        let (checked, lin) = linearity::check(files, asts);
        let mut all = checked.diags.iter().chain(lin.diags.iter());
        let diag = all.next().expect("the read refuses");
        assert_eq!(
            all.count(),
            0,
            "the refusal is the one diagnostic: {:#?}",
            checked.diags
        );
        assert_eq!(diag.code.as_str(), "DS2067");
        assert!(
            diag.message.contains("`shared` is a top-level value"),
            "{diag:?}"
        );
    };
    let mut files = Files::new();
    let a = files.add_source(
        "a.ds",
        concat!(
            "pub fn go() -> int {\n",
            "  take_handle(shared)\n",
            "  0\n",
            "}\n",
        ),
    );
    let b = files.add_source(
        "b.ds",
        &format!("{PRELUDE}pub const shared = open_handle(\"x\")\n"),
    );
    let ast_a = parse(&files, a).unwrap_or_else(|d| panic!("a parses: {d:?}"));
    let ast_b = parse(&files, b).unwrap_or_else(|d| panic!("b parses: {d:?}"));
    order_independent_refusal(&files, &[ast_a.clone(), ast_b.clone()]);
    order_independent_refusal(&files, &[ast_b, ast_a]);
}

/// The loop audit compounds: a loop's audit re-walks its body, and a
/// nested loop runs its own audit inside the outer one, doubling the walk
/// per nesting level. The audit walk mutates nothing (binds, reads, and
/// drops all no-op or dedup), so a nested audit inside an outer one is a
/// pure duplicate re-check; it is skipped, and the walk stays linear in
/// program size. This pins boundedness by completion.
#[test]
fn deeply_nested_loops_finish() {
    for kind in [Kind::For, Kind::While] {
        let mut src = String::from("tag int\nfn deep() -> int {\n");
        let mut closers = String::new();
        for d in 0..30 {
            let indent = (d + 1) * 2;
            let head = match kind {
                Kind::For => format!("for i{d} in 0..2 {{"),
                Kind::While => format!(
                    "var i{d}: int = 0\n{spaces}while i{d} < 2 {{",
                    spaces = " ".repeat(indent)
                ),
            };
            writeln!(src, "{spaces}{head}", spaces = " ".repeat(indent))
                .expect("String writes are infallible");
            let step = match kind {
                Kind::For => format!("const x{d}: int = i{d}"),
                Kind::While => format!("i{d} += 1"),
            };
            writeln!(src, "{spaces}{step}", spaces = " ".repeat(indent + 2))
                .expect("String writes are infallible");
            closers.insert_str(0, &format!("{} }}\n", " ".repeat(indent - 2)));
        }
        src.push_str(&closers);
        src.push_str("  0\n");
        src.push_str("}\n");
        let (checked, linearity) = check(&src);
        assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
        assert_eq!(linearity.moves.len(), 0);
    }
}

enum Kind {
    For,
    While,
}

/// A type-keyed static member call walks its arguments per the member's
/// own signature, exactly like the free spelling: the check
/// converged to one member, so a `move` parameter consumes — before, the
/// walk borrowed the argument unconditionally, the use-after-move behind
/// it stayed live, and the scope exit recorded a second drop beside the
/// parameter's own deinit.
#[test]
fn static_member_call_move_parameter_consumes() {
    let source = format!(
        "{PRELUDE}struct point {{ x: int, y: int }}\nimpl point {{\n  fn make(move h: handle) -> \
         point {{ point {{ x: h.fd, y: 0 }} }}\n}}\npub fn go(p: string) -> int {{\n  const h = \
         open_handle(p)\n  const q = point.make(h)\n  take_handle(h)\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `h` is no longer usable");
    assert_eq!(diag.labels[0].label, "moved here");
    assert_eq!(diag.labels[1].label, "used again here after move");
}

/// The borrow-default half of the same tier: a receiverless member with
/// borrow parameters keeps every argument live, so the later use checks
/// clean and the scope exit drop stays the single death.
#[test]
fn static_member_call_borrow_parameter_stays_live() {
    let source = format!(
        "{PRELUDE}struct point {{ x: int, y: int }}\nimpl point {{\n  fn share(h: handle) -> int \
         {{ h.fd }}\n}}\npub fn go(p: string) -> int {{\n  const h = open_handle(p)\n  const n = \
         point.share(h)\n  share_handle(h)\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(
        lin.diags.is_empty(),
        "a borrowed static-member argument stays live: {:#?}",
        lin.diags
    );
}

/// The served-prefix walk's equivalence contract: the walk a compile
/// runs over `[served prefix, own files]` must answer exactly the one
/// plain walk over the same trees — the park installs the prefix's
/// definition-place states and last-use entries (a member use of a
/// served binding overwrites the parked entry, never adds a second row)
/// and prepends the parked rows in walk order. The second compile over
/// the same park must answer the same: a first member's moves never
/// leak into the park (the snapshot sits at the file boundary), and a
/// parked dead binding stays dead for every later member.
#[test]
fn the_served_prefix_walk_answers_the_one_walk_per_compile() {
    /// One compile over `[prefix, member]`: the plain one walk and the
    /// served split, over a park the first compile fills and the second
    /// installs.
    fn both_ways(
        prefix: &str,
        park: &ds_check::Park<ds_check::ServedLinearity>,
        member: &str,
    ) -> (ds_check::Linearity, ds_check::Linearity) {
        let mut files = Files::new();
        let a = files.add_source("prefix.ds", prefix);
        let b = files.add_source("member.ds", member);
        let asts = [
            parse(&files, a).unwrap_or_else(|d| panic!("prefix parses: {d:?}")),
            parse(&files, b).unwrap_or_else(|d| panic!("member parses: {d:?}")),
        ];
        let ds_check::Analyzed {
            asts,
            package,
            resolutions,
            decls,
            checked,
            ..
        } = ds_check::analyze(&files, &asts);
        assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
        let plain = linearity::linearity_check(&asts, &package, &resolutions, &decls, &checked);
        let served = linearity::linearity_check_served(
            &asts,
            &package,
            &resolutions,
            &decls,
            &checked,
            1,
            park,
        );
        (plain, served)
    }

    /// The two walks answer the same rows in the same order.
    fn assert_same(plain: &ds_check::Linearity, served: &ds_check::Linearity, tag: &str) {
        assert_eq!(plain.diags, served.diags, "diags match ({tag})");
        assert_eq!(plain.moves, served.moves, "moves match ({tag})");
        assert_eq!(plain.drops, served.drops, "drops match ({tag})");
        assert_eq!(plain.last_uses, served.last_uses, "last uses match ({tag})");
        assert!(!plain.moves.is_empty(), "the fixture moves ({tag})");
        assert!(!plain.drops.is_empty(), "the fixture drops ({tag})");
        assert!(
            !plain.last_uses.is_empty(),
            "the fixture tracks uses ({tag})"
        );
    }

    // The served prefix's stand-in: top-level bindings moved and borrowed
    // inside the prefix itself, and bodies exercising the loop join, the
    // branch join, a lambda capture, and a scope-exit drop.
    let prefix = format!(
        "{PRELUDE}{}",
        concat!(
            "pub const held = open_handle(\"held\")\n",
            "pub const held_other = open_handle(\"other\")\n",
            "pub const held2 = open_handle(\"two\")\n",
            "pub const taken = take_handle(held)\n",
            "pub const probe = share_handle(held_other)\n",
            "pub fn walk(p: string) -> int {\n",
            "  const h = open_handle(p)\n",
            "  const two = open_handle(\"two\")\n",
            "  var total = 0\n",
            "  while total < 3 {\n",
            "    total = total + share_handle(two)\n",
            "  }\n",
            "  take_handle(h)\n",
            "}\n",
            "pub fn branchy(p: string) -> int {\n",
            "  const h = open_handle(p)\n",
            "  if share_handle(h) > 1 { 1 } else { 2 }\n",
            "}\n",
            "pub fn capture(p: string) -> int {\n",
            "  const h = open_handle(p)\n",
            "  const f = () -> int { take_handle(h) }\n",
            "  f()\n",
            "}\n",
        )
    );
    // The first member: the cross-file rows ride the initializer surface
    // (the const plan's own ground, the reads a body may never spell).
    // Its initializer borrows a binding the prefix used (the parked
    // last-use entry must be overwritten, not duplicated) and consumes a
    // binding the prefix only declared (a fresh move row whose binder
    // names a prefix span); its body leaves its own value to a
    // scope-exit drop.
    let first = concat!(
        "pub fn main() -> int {\n",
        "  const mine = open_handle(\"mine\")\n",
        "  share_handle(mine)\n",
        "}\n",
        "pub const again = share_handle(held_other)\n",
        "pub const consumed = take_handle(held2)\n",
    );
    // The second member: its initializer uses a binding the prefix
    // moved — the parked dead state must surface the same two-span
    // refusal the one walk reports, proving the boundary state rides
    // the park.
    let second = concat!(
        "pub fn main() -> int {\n",
        "  const fresh = open_handle(\"b\")\n",
        "  take_handle(fresh)\n",
        "}\n",
        "pub const echo = share_handle(held)\n",
    );

    let park = ds_check::Park::new();
    let (plain_first, served_first) = both_ways(&prefix, &park, first);
    assert_same(&plain_first, &served_first, "the filling walk");
    // One row per binder: the member's borrow of `held_other` overwrote
    // the prefix's own use rather than adding a second row beside it.
    let mut binders: Vec<_> = served_first.last_uses.iter().map(|u| u.binder).collect();
    let rows = binders.len();
    binders.sort_unstable_by_key(|span| (span.file.as_u32(), span.start));
    binders.dedup();
    assert_eq!(binders.len(), rows, "one last-use row per binder");
    assert!(
        served_first
            .last_uses
            .iter()
            .any(|u| { u.binder.file.as_u32() != u.at.file.as_u32() }),
        "a member use of a prefix binding rides the merged rows"
    );

    let (plain_second, served_second) = both_ways(&prefix, &park, second);
    assert_same(&plain_second, &served_second, "the installed walk");
    assert!(
        !plain_second.diags.is_empty(),
        "the parked dead binding surfaces for the second member"
    );
}

// The affine-closure kill: a lambda capturing a `var` binding moves it
// into the capture block, so the binding is dead
// in the enclosing scope from the construction on — every later use the
// two-span MovedThenUsed refusal, and a spawn's captures keep the spawn
// seam's acquire discipline (no kill fires for them).

#[test]
fn a_lambda_capturing_a_var_moves_it_into_the_block() {
    // the capture's use inside the body, then the assignment to it: both
    // record the place, and the construction's kill owns the binding
    let (checked, lin) = case(concat!(
        "  var n: int = 0\n",
        "  const cell = (op: int) => {\n",
        "    if op == 1 {\n",
        "      n = n + 1\n",
        "    }\n",
        "    n\n",
        "  }\n",
        "  0\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert_eq!(
        lin.moves.len(),
        1,
        "the construction is the binding's one move row: {:#?}",
        lin.moves
    );
}

#[test]
fn a_moved_var_capture_uses_after_the_construction_refuse() {
    // the read after the construction is a use of the dead binding
    let (checked, lin) = case(concat!(
        "  var n: int = 0\n",
        "  const cell = () => { n = n + 1 }\n",
        "  cell()\n",
        "  n\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.labels[0].label, "moved here");
}

#[test]
fn a_const_capture_keeps_the_borrow_discipline() {
    // a `const` binding's capture copies (the value stays live in the
    // enclosing scope), so a later use reads a live binding
    let (checked, lin) = case(concat!(
        "  const k: int = 3\n",
        "  const cell = () => k + 1\n",
        "  cell() + k\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert!(lin.moves.is_empty(), "no move fires for a const capture");
}

/// The reference vocabulary the position cases share: the checked
/// reference with its one read member, the arena mint, and the containers
/// a value position names.
const REFERENCE_PRELUDE: &str = concat!(
    "pub tag int\n",
    "pub trait Copyable { }\n",
    "pub struct ref[t]\n",
    "impl[t] ref[t] {\n",
    "  fn deref (self) -> t\n",
    "}\n",
    "pub struct arena[t]\n",
    "impl[t] arena[t] {\n",
    "  fn insert (mut self, x: t) -> int\n",
    "  fn ref (self, h: int) -> ref[t]\n",
    "}\n",
    "pub struct list[t]\n",
    "pub struct map[k, v]\n",
    "pub struct cursor { r: ref[int] }\n",
);

fn reference_case(body: &str) -> (ds_check::Checked, ds_check::Linearity) {
    check(&format!("{REFERENCE_PRELUDE}{body}"))
}

#[test]
fn reference_positions_stay_legal() {
    let (checked, lin) = reference_case(concat!(
        "fn copy(r: ref[int]) -> ref[int] { r }\n",
        "fn field(r: ref[int]) -> ref[int] {\n",
        "  const c = cursor { r: r }\n",
        "  c.r\n",
        "}\n",
        "fn tuple_element(t: (ref[int], int)) -> (ref[int], int) { t }\n",
        "fn collection(xs: list[ref[int]]) -> list[ref[int]] { xs }\n",
        "fn value(m: map[int, ref[int]]) -> map[int, ref[int]] { m }\n",
        "fn member(u: int | ref[int]) -> int | ref[int] { u }\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
}

#[test]
fn a_same_fiber_lambda_capture_stays_legal() {
    let (checked, lin) = reference_case(concat!(
        "fn go() -> int {\n",
        "  var a = arena[int]()\n",
        "  const h = a.insert(1)\n",
        "  const r = a.ref(h)\n",
        "  const read = () => r.deref()\n",
        "  read()\n",
        "}\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
}

#[test]
fn a_spawned_bodys_capture_kills_nothing() {
    // the spawn seam acquires one count per Ref capture, so the spawn
    // walk suspends the kill sink: the binding stays live for the
    // enclosing scope's later use
    let (checked, lin) = case(concat!(
        "  var n: int = 0\n",
        "  spawn { n = n + 1 }\n",
        "  n\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert!(
        lin.moves.is_empty(),
        "the spawn seam owns the capture count"
    );
}

// ---- comptime copies -----------------------------------------------------------

/// The ambient facts the `for comptime` seam reads: the copy record's type and
/// the `fields` projection.
fn comptime_case(body: &str) -> (ds_check::Checked, ds_check::Linearity) {
    check(&format!(
        "{PRELUDE}pub struct field {{ name: string, type: type, tag: string }}\npub extern fn \
         fields (t: type) -> ()\n{body}"
    ))
}

#[test]
fn a_nested_comptime_projection_audits_its_own_copies() {
    // `fields(f.type)` unrolls one copy per field of the enclosing
    // copy's own field type: one enclosing field x one cell field is
    // one straight-line copy, so the single move stays legal. Falling
    // back to the runtime-loop discipline would audit the body twice.
    let (checked, lin) = comptime_case(concat!(
        "struct cell { v: int }\n",
        "struct only { one: cell }\n",
        "fn go(p: string) -> int {\n",
        "  const h = open_handle(p)\n",
        "  for comptime f in fields(only) {\n",
        "    for comptime g in fields(f.type) {\n",
        "      take_handle(h)\n",
        "    }\n",
        "  }\n",
        "  0\n",
        "}\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert_eq!(lin.moves.len(), 1, "the copy's one consuming use");
}

#[test]
fn a_second_enclosing_copy_reuses_the_nested_move() {
    // Two enclosing copies x one nested copy each: the second copy's
    // move of the same binding refuses.
    let (checked, lin) = comptime_case(concat!(
        "struct cell { v: int }\n",
        "struct pair { l: cell, r: cell }\n",
        "fn go(p: string) -> int {\n",
        "  const h = open_handle(p)\n",
        "  for comptime f in fields(pair) {\n",
        "    for comptime g in fields(f.type) {\n",
        "      take_handle(h)\n",
        "    }\n",
        "  }\n",
        "  0\n",
        "}\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(
        diag.message,
        "value `h` is moved again on a re-executing path"
    );
}

#[test]
fn a_nested_copy_reads_the_enclosing_copys_binder_facts() {
    // A binder bound inside the enclosing copy and read inside the nested
    // copy resolves its fact through the enclosing copy's path: a `var`
    // captured by a lambda there fires the capture kill (the read after
    // the construction refuses), while an ordinary copyable read stays
    // clean.
    let (checked, lin) = comptime_case(concat!(
        "struct cell { v: int }\n",
        "struct only { one: cell }\n",
        "fn go(p: string) -> int {\n",
        "  for comptime f in fields(only) {\n",
        "    var n: int = 0\n",
        "    for comptime g in fields(f.type) {\n",
        "      const bump = () => n = n + 1\n",
        "      bump()\n",
        "    }\n",
        "    n\n",
        "  }\n",
        "  0\n",
        "}\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `n` is no longer usable");
}

#[test]
fn a_nested_copys_plain_read_of_an_enclosing_binder_stays_clean() {
    // The ordinary read of a binder bound in the enclosing copy keeps its
    // recorded fact through the nested copy's walk: the copyable `k`
    // reads as a borrow, never a move.
    let (checked, lin) = comptime_case(concat!(
        "struct cell { v: int }\n",
        "struct only { one: cell }\n",
        "fn go(p: string) -> int {\n",
        "  for comptime f in fields(only) {\n",
        "    const k: int = 1\n",
        "    for comptime g in fields(f.type) {\n",
        "      const row = f.name + \".\" + g.name + \":${k}\"\n",
        "      row\n",
        "    }\n",
        "    k\n",
        "  }\n",
        "  0\n",
        "}\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert!(
        lin.moves.is_empty(),
        "the plain read borrows: {:#?}",
        lin.moves
    );
}

#[test]
fn an_application_projection_audits_one_copy_per_field() {
    // `fields(t)` over a generic fn's own type parameter projects each
    // call site's application: one field is one straight-line copy, so
    // the single consuming use stays legal.
    let (checked, lin) = comptime_case(concat!(
        "struct one[t] { v: t }\n",
        "fn walk[t](x: one[t], move h: handle) -> int {\n",
        "  for comptime f in fields(t) {\n",
        "    take_handle(h)\n",
        "  }\n",
        "  0\n",
        "}\n",
        "fn go(p: string) -> int {\n",
        "  const inner: one[int] = one { v: 1 }\n",
        "  const q: one[one[int]] = one { v: inner }\n",
        "  walk(q, open_handle(p))\n",
        "}\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
}

#[test]
fn an_application_projections_second_copy_reuses_the_move() {
    // Two projected fields are two straight-line copies: the second
    // copy's consuming use of the same binding refuses.
    let (checked, lin) = comptime_case(concat!(
        "struct pair[t] { a: t, b: t }\n",
        "fn walk[t](x: pair[t], move h: handle) -> int {\n",
        "  for comptime f in fields(t) {\n",
        "    take_handle(h)\n",
        "  }\n",
        "  0\n",
        "}\n",
        "fn go(p: string) -> int {\n",
        "  const q: pair[pair[int]] = pair { a: pair { a: 1, b: 2 }, b: pair { a: 3, b: 4 } }\n",
        "  walk(q, open_handle(p))\n",
        "}\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(
        diag.message,
        "value `h` is moved again on a re-executing path"
    );
}

#[test]
fn a_nested_loop_over_an_application_projection_audits_its_copies() {
    // The nested `fields(f.type)` loop unrolls inside each copy of the
    // application projection: one projected field x one nested field is
    // one use, so the straight-line copy stays legal.
    let (checked, lin) = comptime_case(concat!(
        "struct cell { v: int }\n",
        "struct one[t] { v: t }\n",
        "fn walk[t](x: one[t], move h: handle) -> int {\n",
        "  for comptime f in fields(t) {\n",
        "    for comptime g in fields(f.type) {\n",
        "      take_handle(h)\n",
        "    }\n",
        "  }\n",
        "  0\n",
        "}\n",
        "fn go(p: string) -> int {\n",
        "  const c: cell = cell { v: 1 }\n",
        "  const inner: one[cell] = one { v: c }\n",
        "  const q: one[one[cell]] = one { v: inner }\n",
        "  walk(q, open_handle(p))\n",
        "}\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
}

#[test]
fn a_nested_loop_over_a_two_field_application_refuses_the_second_use() {
    // Two projected fields x one nested copy each: the second enclosing
    // copy's consuming use refuses.
    let (checked, lin) = comptime_case(concat!(
        "struct cell { v: int }\n",
        "struct one[t] { v: t }\n",
        "struct pair[t] { a: t, b: t }\n",
        "fn walk[t](x: one[t], move h: handle) -> int {\n",
        "  for comptime f in fields(t) {\n",
        "    for comptime g in fields(f.type) {\n",
        "      take_handle(h)\n",
        "    }\n",
        "  }\n",
        "  0\n",
        "}\n",
        "fn go(p: string) -> int {\n",
        "  const c: cell = cell { v: 1 }\n",
        "  const q: one[pair[cell]] = one { v: pair { a: c, b: c } }\n",
        "  walk(q, open_handle(p))\n",
        "}\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(
        diag.message,
        "value `h` is moved again on a re-executing path"
    );
}

#[test]
fn a_per_instance_copys_local_binder_carries_its_record() {
    // A binder bound inside a per-instance copy resolves its fact
    // through the expansion's records, folded over the expansions: the
    // double move inside one copy refuses exactly like a written
    // copy's, whose once-check rows the audit read directly.
    let (checked, lin) = comptime_case(concat!(
        "struct cell { v: int }\n",
        "fn walk[t](x: t) -> int {\n",
        "  for comptime f in fields(t) {\n",
        "    const h = open_handle(\"p\")\n",
        "    take_handle(h)\n",
        "    take_handle(h)\n",
        "  }\n",
        "  0\n",
        "}\n",
        "fn go(p: string) -> int {\n",
        "  walk(cell { v: 1 })\n",
        "}\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `h` is no longer usable");
}

#[test]
fn a_per_instance_copys_captured_var_refuses_after_the_construction() {
    // A `var` bound inside a per-instance copy and captured by a lambda
    // there moves at the construction: the copy's tail read refuses,
    // exactly like the written copy's twin.
    let (checked, lin) = comptime_case(concat!(
        "struct cell { v: int }\n",
        "fn walk[t](x: t) -> int {\n",
        "  for comptime f in fields(t) {\n",
        "    var n: int = 0\n",
        "    const bump = () => n = n + 1\n",
        "    bump()\n",
        "    n\n",
        "  }\n",
        "  0\n",
        "}\n",
        "fn go(p: string) -> int {\n",
        "  walk(cell { v: 1 })\n",
        "}\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `n` is no longer usable");
}

#[test]
fn a_per_instance_copys_local_binder_stays_clean_across_shapes() {
    // Two entering shapes of different field counts fold one fact per
    // binder: the copyable local borrows through every copy of both
    // expansions, and no move rows appear.
    let (checked, lin) = comptime_case(concat!(
        "struct cell { v: int }\n",
        "struct pair { l: cell, r: cell }\n",
        "fn walk[t](x: t) -> int {\n",
        "  var seen = 0\n",
        "  for comptime f in fields(t) {\n",
        "    const k: int = 1\n",
        "    seen += k\n",
        "  }\n",
        "  seen\n",
        "}\n",
        "fn go(p: string) -> int {\n",
        "  walk(cell { v: 1 })\n",
        "  walk(pair { l: cell { v: 1 }, r: cell { v: 2 } })\n",
        "}\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert!(
        lin.moves.is_empty(),
        "the copyable local borrows: {:#?}",
        lin.moves
    );
}

#[test]
fn a_written_copys_block_fn_reads_its_copys_records() {
    // A block fn declared inside a written copy types under the copy's
    // scope, so its body's binder facts live in the copy's record and
    // the affine walk reads them through the copy tables: the double
    // move inside the block fn refuses exactly like the copy body's
    // own, and the declaration's own binder rebinds from the record.
    let (checked, lin) = comptime_case(concat!(
        "struct cell { v: int }\n",
        "fn go(p: string) -> int {\n",
        "  for comptime f in fields(cell) {\n",
        "    fn eat() -> int {\n",
        "      const h = open_handle(p)\n",
        "      take_handle(h)\n",
        "      take_handle(h)\n",
        "      0\n",
        "    }\n",
        "    eat()\n",
        "  }\n",
        "  0\n",
        "}\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `h` is no longer usable");
}

#[test]
fn a_per_instance_copys_block_fn_reads_its_expansions_records() {
    // The per-instance expansion's records fold into the walk's copy
    // tables, so a block fn declared inside one reads its own
    // expansion's facts: the double move inside the block fn refuses
    // exactly like the written copy's.
    let (checked, lin) = comptime_case(concat!(
        "struct cell { v: int }\n",
        "fn probe[t](x: t) -> int {\n",
        "  for comptime f in fields(t) {\n",
        "    fn eat() -> int {\n",
        "      const h = open_handle(\"q\")\n",
        "      take_handle(h)\n",
        "      take_handle(h)\n",
        "      0\n",
        "    }\n",
        "    eat()\n",
        "  }\n",
        "  0\n",
        "}\n",
        "fn go(p: string) -> int {\n",
        "  probe(cell { v: 1 })\n",
        "}\n",
    ));
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `h` is no longer usable");
}

#[test]
fn a_var_binding_copies_no_linear_borrow() {
    // A `var` owns a fresh re-storable slot, so the initializer copies a
    // borrowed `~Copyable` value out of its window. The plain alias
    // convention covers a `const` binder alone; the mutable one refuses.
    let source = format!("{PRELUDE}fn take(h: handle) -> int {{\n  var y = h\n  0\n}}\n");
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
    assert_eq!(
        diag.message,
        "value `h` is borrowed for this call; a `~Copyable` value cannot escape its window"
    );
    assert_eq!(diag.labels[0].label, "escape of a borrowed value");
    assert_eq!(diag.labels[1].label, "borrowed here");
}

#[test]
fn a_constant_alias_of_a_borrowed_linear_stays_legal() {
    // The alias convention is the borrow-copy discipline: a `const`
    // binder reads the owner's words, so no second claim anchors and the
    // hook stays with the owning frame.
    let source = format!("{PRELUDE}fn take(h: handle) -> int {{\n  const v = h\n  v.fd\n}}\n");
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
}

#[test]
fn a_constructor_element_copies_no_linear_borrow() {
    // The tuple construction owns a fresh span per element, so a
    // borrowed `~Copyable` element is the same copy the `var` slot
    // refuses.
    let source = format!("{PRELUDE}fn take(h: handle) -> int {{\n  const t = (h, 1)\n  0\n}}\n");
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
    assert_eq!(diag.labels[0].label, "escape of a borrowed value");
}

#[test]
fn a_generic_borrowed_answer_refuses_a_linear_argument() {
    // The generic body's walk reads the unconstrained variable as
    // copyable, so only the site's solved type shows that the callee
    // would copy the borrow out through its answer.
    let source = format!(
        "{PRELUDE}fn id[t](x: t) -> t {{ x }}\nfn go(p: string) -> int {{\n  const h = \
         open_handle(p)\n  const g = id(h)\n  g.fd\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
    assert_eq!(
        diag.labels[0].label,
        "the borrow would escape the callee's window"
    );
    assert_eq!(diag.labels[1].label, "borrowed by the call");
}

#[test]
fn a_consuming_generic_identity_transfers_the_claim() {
    // A `move` parameter owns the value, so the same identity is legal:
    // the callee's registration carries the claim and no second one
    // anchors in the caller.
    let source = format!(
        "{PRELUDE}fn id[t](move x: t) -> t {{ x }}\nfn go(p: string) -> int {{\n  const h = \
         open_handle(p)\n  const g = id(h)\n  g.fd\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    // the caller hands `h` to the call, whose answer `g` owns the claim
    // to its own scope end: one move, one drop
    assert_eq!(lin.moves.len(), 1, "{:#?}", lin.moves);
    assert_eq!(lin.drops.len(), 1, "{:#?}", lin.drops);
}

// ---- the consuming doors -------------------------------------------------------
//
// The member doors the staging spends the payload's deinit claim at: the
// collection store's element (push, insert, set), the map row's key and
// value, the arena's insert, and the `move` payload spellings (the
// channel send, the box store). The claim spends at exactly one door, so
// a second store of one binding refuses; the borrowing probes and the
// container arguments keep the window discipline. The declarations are
// package-local (this suite composes no ambient), keyed by the same
// container names the ambient owns.

const DOORS: &str = concat!(
    "pub tag int\n",
    "pub tag string\n",
    "pub tag bool\n",
    "pub trait Copyable { }\n",
    "pub struct elem: ~Copyable {\n",
    "  id: int\n",
    "  deinit { drop_elem(self.id) }\n",
    "}\n",
    "pub extern fn drop_elem (id: int) -> ()\n",
    "pub struct list[t] {\n",
    "  head: int\n",
    "}\n",
    "impl[t] list[t] {\n",
    "  fn push (mut self, x: t) -> list[t] { self }\n",
    "  fn set (mut self, i: int, x: t) -> list[t] { self }\n",
    "  fn insert (mut self, i: int, x: t) -> list[t] { self }\n",
    "  fn contains (self, x: t) -> bool { true }\n",
    "}\n",
    "pub struct map[k, v] {\n",
    "  head: int\n",
    "}\n",
    "impl[k, v] map[k, v] {\n",
    "  fn set (mut self, key: k, value: v) -> map[k, v] { self }\n",
    "}\n",
    "pub struct arena[t] {\n",
    "  head: int\n",
    "}\n",
    "impl[t] arena[t] {\n",
    "  fn insert (mut self, x: t) -> int { 0 }\n",
    "}\n",
    "pub struct chan[t] {\n",
    "  cap: int\n",
    "}\n",
    "impl[t] chan[t] {\n",
    "  fn send (self, move x: t) -> int { 0 }\n",
    "}\n",
    "pub struct box[t] {\n",
    "  held: int\n",
    "}\n",
    "impl[t] box[t] {\n",
    "  fn set (mut self, move x: t) -> box[t] { self }\n",
    "}\n",
    "pub extern fn share_elem (e: elem) -> int\n",
    "pub extern fn list_push[t] (xs: mut list[t], x: t) -> list[t]\n",
    "pub extern fn map_set[k, v] (m: mut map[k, v], key: k, value: v) -> map[k, v]\n",
    "pub extern fn arena_insert[t] (a: mut arena[t], x: t) -> int\n",
);

fn door_case(body: &str) -> (ds_check::Checked, ds_check::Linearity) {
    check(&format!("{DOORS}fn go() -> int {{\n{body}\n}}\n"))
}

fn expect_one_door_move(body: &str) {
    let (_, lin) = door_case(body);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `r` is no longer usable");
    assert_eq!(diag.notes, ["`r` is `~Copyable` and was consumed"]);
}

#[test]
fn a_stored_element_consumes_at_the_push_door() {
    expect_one_door_move(concat!(
        "  const r = elem { id: 1 }\n",
        "  var xs: list[elem] = list { head: 0 }\n",
        "  xs.push(r)\n",
        "  xs.push(r)\n",
        "  0\n",
    ));
}

#[test]
fn a_stored_element_consumes_at_the_insert_door() {
    expect_one_door_move(concat!(
        "  const r = elem { id: 1 }\n",
        "  var xs: list[elem] = list { head: 0 }\n",
        "  xs.insert(0, r)\n",
        "  xs.insert(0, r)\n",
        "  0\n",
    ));
}

#[test]
fn a_stored_element_consumes_at_the_set_door() {
    expect_one_door_move(concat!(
        "  const r = elem { id: 1 }\n",
        "  var xs: list[elem] = list { head: 0 }\n",
        "  xs.set(0, r)\n",
        "  xs.set(0, r)\n",
        "  0\n",
    ));
}

#[test]
fn a_map_value_consumes_at_the_set_door() {
    expect_one_door_move(concat!(
        "  const r = elem { id: 1 }\n",
        "  var m: map[int, elem] = map { head: 0 }\n",
        "  m.set(1, r)\n",
        "  m.set(1, r)\n",
        "  0\n",
    ));
}

#[test]
fn a_map_key_consumes_at_the_set_door() {
    expect_one_door_move(concat!(
        "  const r = elem { id: 1 }\n",
        "  var m: map[elem, int] = map { head: 0 }\n",
        "  m.set(r, 1)\n",
        "  m.set(r, 1)\n",
        "  0\n",
    ));
}

#[test]
fn an_arena_element_consumes_at_the_insert_door() {
    expect_one_door_move(concat!(
        "  const r = elem { id: 1 }\n",
        "  var a: arena[elem] = arena { head: 0 }\n",
        "  a.insert(r)\n",
        "  a.insert(r)\n",
        "  0\n",
    ));
}

#[test]
fn a_chan_payload_consumes_at_the_send_door() {
    expect_one_door_move(concat!(
        "  const r = elem { id: 1 }\n",
        "  var ch: chan[elem] = chan { cap: 4 }\n",
        "  ch.send(r)\n",
        "  ch.send(r)\n",
        "  0\n",
    ));
}

#[test]
fn a_box_payload_consumes_at_the_set_door() {
    expect_one_door_move(concat!(
        "  const r = elem { id: 1 }\n",
        "  var b: box[elem] = box { held: 0 }\n",
        "  b.set(r)\n",
        "  b.set(r)\n",
        "  0\n",
    ));
}

#[test]
fn a_fresh_element_per_door_still_checks_clean() {
    // The accept leg: every door takes a genuinely fresh value and the
    // one named element stores once, its claim spent at the door (no
    // scope drop behind it).
    let (_, lin) = door_case(concat!(
        "  const r = elem { id: 1 }\n",
        "  var xs: list[elem] = list { head: 0 }\n",
        "  xs.push(r)\n",
        "  xs.insert(0, elem { id: 2 })\n",
        "  xs.set(0, elem { id: 3 })\n",
        "  var m: map[int, elem] = map { head: 0 }\n",
        "  m.set(1, elem { id: 4 })\n",
        "  var a: arena[elem] = arena { head: 0 }\n",
        "  a.insert(elem { id: 5 })\n",
        "  var ch: chan[elem] = chan { cap: 4 }\n",
        "  ch.send(elem { id: 6 })\n",
        "  var b: box[elem] = box { held: 0 }\n",
        "  b.set(elem { id: 7 })\n",
        "  0\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert_eq!(lin.moves.len(), 1, "{:#?}", lin.moves);
    // the four value-container bindings die at the body's scope end (the
    // chan handle copies whatever the payload claims, so it owes no
    // drop); the named element's claim spent at the push, so it owes no
    // drop either
    assert_eq!(lin.drops.len(), 4, "{:#?}", lin.drops);
}

#[test]
fn a_probe_element_keeps_its_borrow() {
    // A probe reads the element and never stores it, so the element's
    // claim never spends at the probe and one binding probes twice.
    let (_, lin) = door_case(concat!(
        "  const r = elem { id: 1 }\n",
        "  var xs: list[elem] = list { head: 0 }\n",
        "  xs.contains(r)\n",
        "  xs.contains(r)\n",
        "  0\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert!(lin.moves.is_empty(), "{:#?}", lin.moves);
}

#[test]
fn a_container_argument_keeps_its_borrow_at_free_calls() {
    // The shared-word container borrows its object: the payload claims
    // ride behind the word, the word copies, and a free call over the
    // container stays a window (the discipline the DS3005 escape pins
    // hold).
    let source = format!(
        "{DOORS}fn share(xs: list[elem]) -> int {{\n    const h = xs.head\n    h\n  }}\nfn go() \
         -> int {{\n  const xs: list[elem] = list {{ head: 0 }}\n  share(xs)\n  share(xs)\n  \
         0\n}}\n"
    );
    let (_, lin) = check(&source);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert!(lin.moves.is_empty(), "{:#?}", lin.moves);
}

#[test]
fn a_by_value_resource_argument_keeps_its_window() {
    // A plain parameter over a `~Copyable` value is a borrowing window
    // (the DS3005 escape family pins the discipline): one binding passes
    // twice, and the owner's scope end fires the hook once.
    let source = format!(
        "{DOORS}fn take(e: elem) -> int {{ e.id }}\nfn go() -> int {{\n  const r = elem {{ id: 1 \
         }}\n  take(r)\n  take(r)\n  0\n}}\n"
    );
    let (_, lin) = check(&source);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert!(lin.moves.is_empty(), "{:#?}", lin.moves);
    assert_eq!(lin.drops.len(), 1, "{:#?}", lin.drops);
}

#[test]
fn a_borrowed_window_element_refuses_at_the_store_door() {
    // The window's value cannot feed a consuming door: the store spends
    // the claim the window does not hold, so the escape rejects.
    let source = format!(
        "{DOORS}fn go(e: elem) -> int {{\n  var xs: list[elem] = list {{ head: 0 }}\n  \
         xs.push(e)\n  0\n}}\n"
    );
    let (_, lin) = check(&source);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
}

// The free spellings of the same door members walk the same doors: the
// extern's own name keys the free rows, the receiver feeds the first
// argument exactly like the member route, so a second store of one
// binding through `list_push`/`map_set`/`arena_insert` refuses the way
// `xs.push` does, and the lowering's free staging spends the claim at
// exactly the door the walk reports.

#[test]
fn a_stored_element_consumes_at_the_free_push_spelling() {
    expect_one_door_move(concat!(
        "  const r = elem { id: 1 }\n",
        "  var xs: list[elem] = list { head: 0 }\n",
        "  list_push(xs, r)\n",
        "  list_push(xs, r)\n",
        "  0\n",
    ));
}

#[test]
fn a_stored_element_consumes_at_the_free_push_dot_spelling() {
    // The dot-call reading the free fn keeps walks the free tier: the
    // receiver feeds the first argument, the element door stays door 1.
    expect_one_door_move(concat!(
        "  const r = elem { id: 1 }\n",
        "  var xs: list[elem] = list { head: 0 }\n",
        "  xs.list_push(r)\n",
        "  xs.list_push(r)\n",
        "  0\n",
    ));
}

#[test]
fn a_map_value_consumes_at_the_free_set_spelling() {
    expect_one_door_move(concat!(
        "  const r = elem { id: 1 }\n",
        "  var m: map[int, elem] = map { head: 0 }\n",
        "  map_set(m, 1, r)\n",
        "  map_set(m, 1, r)\n",
        "  0\n",
    ));
}

#[test]
fn a_map_key_consumes_at_the_free_set_spelling() {
    expect_one_door_move(concat!(
        "  const r = elem { id: 1 }\n",
        "  var m: map[elem, int] = map { head: 0 }\n",
        "  map_set(m, r, 1)\n",
        "  map_set(m, r, 1)\n",
        "  0\n",
    ));
}

#[test]
fn an_arena_element_consumes_at_the_free_insert_spelling() {
    expect_one_door_move(concat!(
        "  const r = elem { id: 1 }\n",
        "  var a: arena[elem] = arena { head: 0 }\n",
        "  arena_insert(a, r)\n",
        "  arena_insert(a, r)\n",
        "  0\n",
    ));
}

#[test]
fn a_borrowed_window_element_refuses_at_the_free_store_door() {
    // The window's value cannot feed the free spelling's door either:
    // the consume sets the escape, so the same DS3005 rejects.
    let source = format!(
        "{DOORS}fn go(e: elem) -> int {{\n  var xs: list[elem] = list {{ head: 0 }}\n  \
         list_push(xs, e)\n  0\n}}\n"
    );
    let (_, lin) = check(&source);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
}

#[test]
fn a_fresh_element_per_free_spelling_still_checks_clean() {
    // The accept leg mirrors the member doors': every free door takes a
    // genuinely fresh value, the one named element stores once and its
    // claim spends at the door, and the value containers die at the
    // body's scope end.
    let (_, lin) = door_case(concat!(
        "  const r = elem { id: 1 }\n",
        "  var xs: list[elem] = list { head: 0 }\n",
        "  list_push(xs, r)\n",
        "  var m: map[int, elem] = map { head: 0 }\n",
        "  map_set(m, 1, elem { id: 2 })\n",
        "  var a: arena[elem] = arena { head: 0 }\n",
        "  arena_insert(a, elem { id: 3 })\n",
        "  0\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert_eq!(lin.moves.len(), 1, "{:#?}", lin.moves);
    // the three value-container bindings die at the body's scope end;
    // the named element's claim spent at the push, so it owes no drop
    assert_eq!(lin.drops.len(), 3, "{:#?}", lin.drops);
}

#[test]
fn a_shared_element_container_stays_a_share_at_the_free_door() {
    // A `list[elem]` element argument claims nothing of its own (the
    // shared-word container borrows its object), so the free door keeps
    // it a borrowing share and one binding stores twice.
    let (_, lin) = door_case(concat!(
        "  const inner: list[elem] = list { head: 0 }\n",
        "  var outer: list[list[elem]] = list { head: 0 }\n",
        "  list_push(outer, inner)\n",
        "  list_push(outer, inner)\n",
        "  0\n",
    ));
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert!(lin.moves.is_empty(), "{:#?}", lin.moves);
}

// ---- the solved heads and the embedded claims -----------------------------------
//
// The walk re-reads the tier decision the selector solved, without the
// solver: a written head counts by the alias table's solved head, a
// concrete-arg application covers only when the receiver's own application
// args carry its args, and an unmarked struct's field-embedded claim
// consumes at the store door exactly where the staging spends it. The
// probes are the review's, red on the landed walk.

const ALIASED: &str = concat!(
    "pub type Meters = int\n",
    "pub struct holder {\n",
    "  a: int\n",
    "}\n",
    "impl holder {\n",
    "  fn weigh (self, move e: elem) -> int { 999 }\n",
    "}\n",
    "pub fn weigh (m: Meters, gate: elem) -> int { gate.id }\n",
);

#[test]
fn an_alias_resolved_head_keeps_the_free_tier() {
    // `Meters` solves to int in the same table the selector reads, so the
    // free `weigh` keeps the dot-call preference over the int receiver;
    // the same-named member over `holder` never serves the call, and its
    // `move` payload is no one's move.
    let source = format!(
        "{DOORS}{ALIASED}fn go() -> int {{\n  const m: Meters = 5\n  const e = elem {{ id: 1 \
         }}\n  m.weigh(e)\n  drop_elem(e.id)\n  0\n}}\n"
    );
    let (_, lin) = check(&source);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert!(lin.moves.is_empty(), "{:#?}", lin.moves);
}

const COEXIST: &str = concat!(
    "pub struct plain {\n",
    "  id: int\n",
    "}\n",
    "pub struct other: ~Copyable {\n",
    "  id: int\n",
    "  deinit { drop_other(self.id) }\n",
    "}\n",
    "pub extern fn drop_other (id: int) -> ()\n",
    "pub struct pair[t] {\n",
    "  v: t\n",
    "}\n",
    "impl[t] pair[t] {\n",
    "  fn grab (self, g: t) -> int { 0 }\n",
    "}\n",
    "pub fn grab (p: pair[plain], move e: other) -> int { 0 }\n",
);

#[test]
fn a_concrete_arg_application_leaves_the_free_tier() {
    // `pair[plain]` contains no `pair[other]`: the selector serves the
    // member `grab`, whose `g: t` parameter stays the receiver's own
    // window — the free grab's `move e` payload is no one's move.
    let source = format!(
        "{DOORS}{COEXIST}fn go() -> int {{\n  const p: pair[other] = pair {{ v: other {{ id: 2 }} \
         }}\n  const r = other {{ id: 3 }}\n  p.grab(r)\n  drop_other(r.id)\n  0\n}}\n"
    );
    let (_, lin) = check(&source);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert!(lin.moves.is_empty(), "{:#?}", lin.moves);
}

#[test]
fn an_unmarked_structs_embedded_claim_spends_at_the_push_door() {
    // The staging collects the claim through the unmarked `wrap` (the
    // element walk reads the fields), so the store door spends it at the
    // first push and the second store reads the dead binding.
    let source = format!(
        "{DOORS}pub struct wrap {{\n  e: elem\n}}\nfn go() -> int {{\n  const w = wrap {{ e: elem \
         {{ id: 1 }} }}\n  var xs: list[wrap] = list {{ head: 0 }}\n  xs.push(w)\n  xs.push(w)\n  \
         0\n}}\n"
    );
    let (_, lin) = check(&source);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `w` is no longer usable");
}

#[test]
fn an_unmarked_struct_without_claims_keeps_its_window() {
    // No embedded claim, no door spending: one binding stores twice and
    // the container's own drop owns nothing.
    let source = format!(
        "{DOORS}pub struct plain_wrap {{\n  n: int\n}}\nfn go() -> int {{\n  const w = plain_wrap \
         {{ n: 1 }}\n  var xs: list[plain_wrap] = list {{ head: 0 }}\n  xs.push(w)\n  \
         xs.push(w)\n  0\n}}\n"
    );
    let (_, lin) = check(&source);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert!(lin.moves.is_empty(), "{:#?}", lin.moves);
}

/// The value-position subscript and the checked `get` member are two
/// spellings of one borrowing element read: neither moves the receiver,
/// so a `~Copyable` container stays usable after either, and the
/// element word hands off under its own move discipline alone.
#[test]
fn a_value_position_subscript_read_borrows_the_container() {
    let surface = concat!(
        "pub struct list[t]\n",
        "pub extern fn list_len[t] (xs: list[t]) -> int\n",
        "pub extern fn list_take[t] (move xs: list[t]) -> int\n",
        "impl[t] list[t] {\n",
        "  fn get (self, i: int) -> t | none\n",
        "}\n",
    );
    for body in [
        // the subscript reads the element without moving the container
        "  const xs = [open_handle(p), open_handle(p)]\n  const h = xs[0]\n  list_len(xs)\n  \
         h.fd\n",
        // the element word hands off into a consuming call while the
        // container stays usable
        "  const xs = [open_handle(p), open_handle(p)]\n  const n = take_handle(xs[0])\n  \
         list_len(xs)\n  n\n",
    ] {
        let source = format!("{PRELUDE}{surface}fn go(p: string) -> int {{\n{body}}}\n");
        let (checked, lin) = check(&source);
        assert!(
            checked.diags.is_empty(),
            "{source} checks clean: {:#?}",
            checked.diags
        );
        assert!(lin.diags.is_empty(), "{source} borrows: {:#?}", lin.diags);
    }
    // the checked `get` member over a deinit-carrying element refuses
    // at the call (the checked read has no copy-out for a claiming
    // element); the refusal costs the affine pass nothing — the
    // receiver's own borrow discipline is not the face
    let source = format!(
        "{PRELUDE}{surface}fn go(p: string) -> int {{\n  const xs = [open_handle(p), \
         open_handle(p)]\n  const cell = xs.get(0)\n  list_len(xs)\n  0\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert_eq!(
        checked
            .diags
            .iter()
            .map(|diag| diag.code.as_str())
            .collect::<Vec<_>>(),
        ["DS3009"],
        "{source} refuses the claiming element read: {:#?}",
        checked.diags
    );
    assert!(lin.diags.is_empty(), "{source} borrows: {:#?}", lin.diags);
    // a consuming hand-off of the whole container still moves it
    let source = format!(
        "{PRELUDE}{surface}fn go(p: string) -> int {{\n  const xs = [open_handle(p), \
         open_handle(p)]\n  const n = list_take(xs)\n  list_len(xs)\n  n\n}}\n"
    );
    let (_, lin) = check(&source);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
}

/// A spawned body over a narrowed owned handle reads the pinned face
/// (the narrow crossing the spawn entry checks clean), and the capture
/// is still a real move: the use after the nursery keeps the two-span
/// refusal — the narrowing landing must not weaken the affine rules.
#[test]
fn flow_a_spawned_narrowed_capture_still_moves() {
    let source = format!(
        "{PRELUDE}pub tag io_err\npub extern fn maybe (p: string) -> handle | io_err\nfn go(p: \
         string) -> int {{\n  const h = maybe(p)\n  if h is io_err {{ return 0 }}\n  nursery \
         {{\n    spawn {{ share_handle(h) }}\n  }}\n  take_handle(h)\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert!(
        checked.diags.is_empty(),
        "{source} checks clean over the narrowed capture: {:#?}",
        checked.diags
    );
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `h` is no longer usable");
    assert_eq!(diag.labels.len(), 2);
    assert_eq!(diag.labels[0].label, "moved here");
    assert_eq!(diag.labels[1].label, "used again here after move");
}

// ---- trait default bodies: the receiver's unknown affinity -----------------

/// The shared surface of the default-body cases: the trait's consuming
/// sibling spelling the whole trait head.
const DEFAULT_BODY_HEAD: &str =
    concat!("pub trait releasable {\n", "  fn burn(move self) -> int\n",);

#[test]
fn a_default_body_consuming_dispatch_refuses_like_an_inherent_receiver() {
    // The default body's receiver names no concrete type, so its affinity
    // is unknown: any impl may hand the body a deinit-carrying receiver.
    // The recorded fact is non-copyable, and the consuming sibling call
    // takes the same borrowed-window escape the inherent member's
    // borrowed non-copyable receiver takes.
    let source = format!(
        "{PRELUDE}impl handle {{\n  fn peek(self) -> int {{ self.fd }}\n}}\n{DEFAULT_BODY_HEAD}  \
         fn release(self) -> int {{\n    self.burn()\n  }}\n}}\nimpl releasable for handle {{\n  \
         fn burn(move self) -> int {{ self.fd }}\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
    assert_eq!(
        diag.message,
        "value `self` is borrowed for this call; a `~Copyable` value cannot escape its window"
    );
    assert_eq!(diag.labels[0].label, "escape of a borrowed value");
    assert_eq!(diag.labels[1].label, "borrowed here");
}

#[test]
fn a_claim_free_consuming_default_body_refuses_for_unknown_affinity() {
    // The impl's receiver copies freely, but the trait names no concrete
    // type: the default body must hold for a deinit-carrying impl too,
    // so the consuming dispatch refuses here as well. A default body
    // that needs a consuming receiver re-declares the member in the
    // impl, where the concrete facts track the moves.
    let source = format!(
        "{PRELUDE}pub struct token: ~Copyable {{\n  id: int\n}}\n{DEFAULT_BODY_HEAD}  fn \
         release(self) -> int {{\n    self.burn()\n  }}\n}}\nimpl releasable for token {{\n  fn \
         burn(move self) -> int {{ self.id }}\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
    assert_eq!(diag.labels[0].label, "escape of a borrowed value");
}

#[test]
fn the_bounded_spellings_change_no_default_body_affinity() {
    // The `~Copyable` super and the generic marker both permit a
    // deinit-carrying impl, so neither makes the receiver's affinity
    // known: the consuming default body refuses under both spellings.
    let super_spelling = format!(
        "{PRELUDE}pub struct token: ~Copyable {{\n  id: int\n}}\npub trait releasable: ~Copyable \
         {{\n  fn burn(move self) -> int\n  fn release(self) -> int {{\n    self.burn()\n  \
         }}\n}}\nimpl releasable for token {{\n  fn burn(move self) -> int {{ self.id }}\n}}\n"
    );
    let (checked, lin) = check(&super_spelling);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
    let marker_spelling = format!(
        "{PRELUDE}pub struct token: ~Copyable {{\n  id: int\n}}\npub trait releasable[t: \
         ~Copyable] {{\n  fn burn(move self) -> int\n  fn release(self) -> int {{\n    \
         self.burn()\n  }}\n}}\nimpl releasable[token] for token {{\n  fn burn(move self) -> int \
         {{ self.id }}\n}}\n"
    );
    let (checked, lin) = check(&marker_spelling);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
}

#[test]
fn default_body_borrow_dispatches_and_impl_receivers_stay_accepted() {
    // The honest fact changes only consuming uses: a default body
    // dispatching a borrowing sibling stays clean, and the impl's own
    // member keeps its concrete receiver facts (the borrowed inherent
    // receiver's consuming dispatch still refuses, the direct shape the
    // default body now matches).
    let source = format!(
        "{PRELUDE}pub trait peekable {{\n  fn peek(self) -> int\n  fn release(self) -> int {{\n   \
         self.peek()\n  }}\n}}\nimpl peekable for handle {{\n  fn peek(self) -> int {{ self.fd \
         }}\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    let inherent = format!(
        "{PRELUDE}impl handle {{\n  fn burn(move self) -> int {{ self.fd }}\n  fn release(self) \
         -> int {{\n    self.burn()\n  }}\n}}\n"
    );
    let (checked, lin) = check(&inherent);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
}

#[test]
fn a_move_self_default_body_tracks_its_receiver_moves() {
    // A consuming receiver row hands the default body a real owner: the
    // first sibling call moves it, the second refuses as a use after
    // move, and an unused receiver owes the body-end deinit drop.
    let source = format!(
        "{PRELUDE}impl handle {{\n  fn peek(self) -> int {{ self.fd }}\n}}\npub trait releasable \
         {{\n  fn burn(move self) -> int\n  fn keep(move self) -> int {{\n    0\n  }}\n  fn \
         release(move self) -> int {{\n    self.burn()\n    self.burn()\n  }}\n}}\nimpl \
         releasable for handle {{\n  fn burn(move self) -> int {{ self.fd }}\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.message, "value `self` is no longer usable");
    assert_eq!(diag.labels[0].label, "moved here");
    assert_eq!(diag.labels[1].label, "used again here after move");
    assert_eq!(lin.moves.len(), 1, "the first sibling call owns the move");
    let unused = format!(
        "{PRELUDE}pub trait releasable {{\n  fn burn(move self) -> int\n  fn keep(move self) -> \
         int {{\n    0\n  }}\n}}\nimpl releasable for handle {{\n  fn burn(move self) -> int {{ \
         self.fd }}\n}}\n"
    );
    let (checked, lin) = check(&unused);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    // Both consuming receivers die at their body ends: the default
    // body's `keep` and the impl member's `burn`, the same drop fact.
    assert_eq!(
        lin.drops.len(),
        2,
        "each owned receiver owes its body-end deinit: {:#?}",
        lin.drops
    );
}

// ---- trait default bodies: the per-impl receiver facts ----------------------

/// The copyable-impl surface: a plain struct whose receiver copies freely,
/// the consuming sibling the default body dispatches, and the impl handing
/// the body that receiver.
const COPYABLE_IMPL_HEAD: &str = concat!(
    "pub struct point { x: int }\n",
    "pub trait releasable {\n",
    "  fn burn(move self) -> int\n",
);

#[test]
fn a_consuming_default_body_rescues_over_claim_free_copyable_impls() {
    // Every impl handing the body a receiver is claim-free and copies: the
    // per-impl walk drives the receiver's fact from the impl's own head, so
    // the consuming dispatch off the borrowed receiver takes the
    // borrow-copy discipline the inherent member over the same receiver
    // takes. The declaration walk's blanket row still stands underneath —
    // the shared body's lowering story — so no move or drop appears.
    let source = format!(
        "{PRELUDE}{COPYABLE_IMPL_HEAD}  fn release(self) -> int {{\n    self.burn()\n  \
         }}\n}}\nimpl releasable for point {{\n  fn burn(move self) -> int {{ self.x }}\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    assert!(
        lin.moves.is_empty() && lin.drops.is_empty(),
        "the blanket walk's rows, not a per-impl walk's, stand: {:#?}",
        (lin.moves, lin.drops)
    );
    // The inherent member over the same copyable receiver answers the same.
    let inherent = format!(
        "{PRELUDE}pub struct point {{ x: int }}\nimpl point {{\n  fn burn(move self) -> int {{ \
         self.x }}\n  fn release(self) -> int {{\n    self.burn()\n  }}\n}}\n"
    );
    let (checked, lin) = check(&inherent);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
}

#[test]
fn a_double_consuming_default_body_rescues_over_a_copyable_impl() {
    // Two consuming dispatches off a `move self` receiver copy twice over a
    // copyable impl: the per-impl fact answers, the body checks, and no
    // use-after-move fires — the same answer the inherent member gives.
    let source = format!(
        "{PRELUDE}{COPYABLE_IMPL_HEAD}  fn release(move self) -> int {{\n    self.burn()\n    \
         self.burn()\n  }}\n}}\nimpl releasable for point {{\n  fn burn(move self) -> int {{ \
         self.x }}\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
    let inherent = format!(
        "{PRELUDE}pub struct point {{ x: int }}\nimpl point {{\n  fn burn(move self) -> int {{ \
         self.x }}\n  fn release(move self) -> int {{\n    self.burn()\n    self.burn()\n  \
         }}\n}}\n"
    );
    let (checked, lin) = check(&inherent);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    assert!(lin.diags.is_empty(), "{:#?}", lin.diags);
}

#[test]
fn a_claim_carrying_impl_keeps_the_consuming_default_refusal() {
    // A `~Copyable` impl's receiver claims: its walk keeps the blanket
    // fact, the consuming dispatch off the borrowed receiver refuses, and
    // one clean copyable sibling does not rescue the pair.
    let linear = format!(
        "{PRELUDE}{COPYABLE_IMPL_HEAD}  fn release(self) -> int {{\n    self.burn()\n  \
         }}\n}}\nimpl releasable for point {{\n  fn burn(move self) -> int {{ self.x }}\n}}\nimpl \
         releasable for handle {{\n  fn burn(move self) -> int {{ self.fd }}\n}}\n"
    );
    let (checked, lin) = check(&linear);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
    assert_eq!(diag.labels[0].label, "escape of a borrowed value");
}

#[test]
fn the_per_impl_walks_report_each_finding_once() {
    // A body walked under N impls reports each finding once: two
    // claim-carrying heads both find the second dispatch dishonest, the
    // reported set dedupes them to one diagnostic, and the blanket walk's
    // single move row stands (a per-impl row never reaches the shared
    // body's lowering story).
    let source = format!(
        "{PRELUDE}pub struct ticket: ~Copyable {{ id: int }}\npub trait releasable {{\n  fn \
         burn(move self) -> int\n  fn release(move self) -> int {{\n    self.burn()\n    \
         self.burn()\n  }}\n}}\nimpl releasable for handle {{\n  fn burn(move self) -> int {{ \
         self.fd }}\n}}\nimpl releasable for ticket {{\n  fn burn(move self) -> int {{ self.id \
         }}\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3001");
    assert_eq!(diag.labels[0].label, "moved here");
    assert_eq!(diag.labels[1].label, "used again here after move");
    assert_eq!(
        lin.moves.len(),
        1,
        "the blanket walk's row alone stands: {:#?}",
        lin.moves
    );
}

#[test]
fn an_impl_less_consuming_default_body_still_refuses() {
    // No impl stands: the blanket fact answers alone, the honest refusal
    // the declaration walk has carried all along.
    let source = format!(
        "{PRELUDE}{COPYABLE_IMPL_HEAD}  fn release(self) -> int {{\n    self.burn()\n  }}\n}}\n"
    );
    let (checked, lin) = check(&source);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
    assert_eq!(diag.labels[0].label, "escape of a borrowed value");
}

#[test]
fn a_generic_impl_keeps_the_blanket_refusal() {
    // A generic head names no concrete receiver, so no instance fact
    // stands for it: the blanket refusal answers, and a concrete copyable
    // sibling's clean walk does not rescue the pair.
    let generic = format!(
        "{PRELUDE}{COPYABLE_IMPL_HEAD}  fn release(self) -> int {{\n    self.burn()\n  \
         }}\n}}\nimpl releasable for point {{\n  fn burn(move self) -> int {{ self.x }}\n}}\npub \
         struct pair[t] {{ rest: t, weight: int }}\nimpl[t] releasable for pair[t] {{\n  fn \
         burn(move self) -> int {{ self.weight }}\n}}\n"
    );
    let (checked, lin) = check(&generic);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
    assert_eq!(diag.labels[0].label, "escape of a borrowed value");
    // The generic impl alone answers the same way.
    let alone = format!(
        "{PRELUDE}{COPYABLE_IMPL_HEAD}  fn release(self) -> int {{\n    self.burn()\n  \
         }}\n}}\npub struct pair[t] {{ rest: t, weight: int }}\nimpl[t] releasable for pair[t] \
         {{\n  fn burn(move self) -> int {{ self.weight }}\n}}\n"
    );
    let (checked, lin) = check(&alone);
    assert!(checked.diags.is_empty(), "{:#?}", checked.diags);
    let diag = expect_one(&lin);
    assert_eq!(diag.code.as_str(), "DS3005");
}
