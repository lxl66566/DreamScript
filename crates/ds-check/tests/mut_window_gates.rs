//! The `mut` window argument's storage reach: every argument bound to a
//! `mut` window parameter roots at a place whose storage the window can
//! reach, so a field or index chain gates on its root exactly like the
//! assignment door's place chain, a computed argument refuses as the
//! silent drop it is, and a value born at the argument's own spelling
//! stays legal. The bare-path spellings keep their gates and texts.

use ds_check::type_check;
use ds_diag::Files;
use ds_parse::parse;

const AMBIENT: &str = concat!(
    "pub tag int\n",
    "pub tag string\n",
    "pub tag bool\n",
    "pub trait Copyable { }\n",
    "pub struct page { url: string }\n",
    "pub struct arena[t]\n",
    "impl[t] arena[t] {\n",
    "  fn insert (mut self, x: t) -> int\n",
    "}\n",
    "pub struct list[t]\n",
    "pub extern fn list_get[t] (xs: list[t], i: int) -> t | none\n",
    "pub extern fn list_push[t] (xs: mut list[t], x: t) -> ()\n",
    "pub struct map[k, v]\n",
    "pub struct cell[t]\n",
    "pub struct W { a: arena[int] }\n",
    "pub struct S { c: cell[int] }\n",
    "pub struct P { c: cell[int], f: int }\n",
    "pub struct keeper { }\n",
    "impl keeper {\n",
    "  fn fill (self, a: mut arena[int]) -> int\n",
    "}\n",
    "pub extern fn touch (mut a: arena[int]) -> int\n",
    "pub extern fn bump (mut n: int) -> int\n",
    "pub extern fn first (xs: list[int]) -> int\n",
    "pub extern fn alen (a: arena[int]) -> int\n",
    "pub extern fn poke (mut c: cell[int]) -> int\n",
);

/// Type-checks `source` beside the window ambient, rendering every
/// diagnostic as one `CODE message` line.
fn check(source: &str) -> Vec<String> {
    let mut files = Files::new();
    let amb = files.add_source("ambient.ds", AMBIENT);
    let src = files.add_source("probe.ds", source);
    let asts = [
        parse(&files, amb).expect("the ambient parses"),
        parse(&files, src).expect("the probe parses"),
    ];
    let checked = type_check(&files, &asts);
    checked
        .diags
        .iter()
        .map(|diag| format!("{} {}", diag.code.as_str(), diag.message))
        .collect()
}

#[test]
fn a_spawned_bodys_field_chain_refuses_at_its_root() {
    // the two-spawn race the bare spelling already refuses: the window
    // the children open through `w.a` roots at `w`, and `w` outlives
    // the nursery block the spawns join at
    const REJECTED: &str = "DS3008 `w` outlives this nursery block; a spawned body may never hold \
                            a `mut` window over it";
    assert_eq!(
        check(concat!(
            "fn main() -> int {\n",
            "  var w = W { a: arena[int]() }\n",
            "  nursery {\n",
            "    spawn { touch(w.a) }\n",
            "    spawn { touch(w.a) }\n",
            "  }\n",
            "  0\n",
            "}\n",
        )),
        [REJECTED, REJECTED],
    );
}

#[test]
fn a_const_roots_chain_refuses_ds3006_per_spelling() {
    const REJECTED: &str = "DS3006 `w` is a `const` binding; a `mut` window needs a `var` receiver";
    // the free spelling
    assert_eq!(
        check("fn main() -> int {\n  const w = W { a: arena[int]() }\n  touch(w.a)\n  0\n}\n"),
        [REJECTED],
    );
    // the member spelling gates the same root
    assert_eq!(
        check("fn main() -> int {\n  const w = W { a: arena[int]() }\n  w.a.insert(1)\n  0\n}\n"),
        [REJECTED],
    );
}

#[test]
fn a_members_mut_argument_gates_like_a_free_calls() {
    const REJECTED: &str = "DS3006 `a` is a `const` binding; a `mut` window needs a `var` receiver";
    // a member's non-receiver `mut` parameter windows the caller's
    // storage exactly like a free fn's, so the argument tail gates the
    // same root
    assert_eq!(
        check(concat!(
            "fn main() -> int {\n",
            "  const k = keeper { }\n",
            "  const a = arena[int]()\n",
            "  k.fill(a)\n",
            "  0\n",
            "}\n",
        )),
        [REJECTED],
    );
    // the mutable argument keeps the window
    assert_eq!(
        check(concat!(
            "fn main() -> int {\n",
            "  const k = keeper { }\n",
            "  var a = arena[int]()\n",
            "  k.fill(a)\n",
            "  0\n",
            "}\n",
        )),
        Vec::<String>::new(),
    );
}

#[test]
fn an_index_chain_refuses_at_an_iterated_root() {
    // `xs[0]` roots at `xs`: the loop's iterated binding, whose element
    // count froze at entry
    assert_eq!(
        check(concat!(
            "fn main() -> int {\n",
            "  var xs = [1, 2, 3]\n",
            "  for x in xs {\n",
            "    bump(xs[0])\n",
            "  }\n",
            "  0\n",
            "}\n",
        )),
        [
            "DS3007 `xs` is this loop's iterated binding; its element count froze at loop entry, \
             so a `mut` window over it inside the body never joins this loop's walk"
        ],
    );
}

#[test]
fn a_computed_argument_refuses_as_the_silent_drop() {
    // a plain call's answer is no caller storage: the callee's window
    // mutates a temporary that dies with the call, so the spelling
    // refuses instead of silently dropping the mutations
    assert_eq!(
        check("fn main() -> int {\n  var xs = [1, 2, 3]\n  bump(first(xs))\n  0\n}\n"),
        [
            "DS2001 this argument computes a value, so a `mut` window over it reaches no caller \
             storage: the callee's mutations die with the temporary"
        ],
    );
    // a projection over a call result computes too
    assert_eq!(
        check("fn main() -> int {\n  const w = W { a: arena[int]() }\n  bump(alen(w.a))\n  0\n}\n"),
        [
            "DS2001 this argument computes a value, so a `mut` window over it reaches no caller \
             storage: the callee's mutations die with the temporary"
        ],
    );
}

#[test]
fn a_cell_behind_a_field_refuses_at_its_root() {
    assert_eq!(
        check("fn main() -> int {\n  var s = S { c: cell[int](5) }\n  poke(s.c)\n  0\n}\n"),
        [
            "DS2001 `s` carries a shared cell; a `mut` window never hands out over the \
             shared-handle domain — the single-fiber domain, not a count, makes each named member \
             call exclusive, and `set` is the only write"
        ],
    );
}

#[test]
fn a_cell_carrying_root_refuses_the_store_like_the_member_call() {
    const REJECTED: &str = "DS2001 `p` carries a shared cell; a `mut` window never hands out over \
                            the shared-handle domain — the single-fiber domain, not a count, \
                            makes each named member call exclusive, and `set` is the only write";
    // the member spelling's argument chain roots at `p`
    assert_eq!(
        check("fn main() -> int {\n  var p = P { c: cell[int](1), f: 0 }\n  poke(p.c)\n  0\n}\n"),
        [REJECTED],
    );
    // the place store is the same `mut` window spelled as an assignment:
    // the same receiver refuses at the store's own spelling
    assert_eq!(
        check("fn main() -> int {\n  var p = P { c: cell[int](1), f: 0 }\n  p.f = 2\n  0\n}\n"),
        [REJECTED],
    );
    // a receiver without a shared-object member stays green at both
    // spellings
    for source in [
        "fn main() -> int {\n  var w = W { a: arena[int]() }\n  w.a = arena[int]()\n  0\n}\n",
        "fn main() -> int {\n  var w = W { a: arena[int]() }\n  w.a.insert(1)\n  0\n}\n",
    ] {
        assert_eq!(check(source), Vec::<String>::new(), "{source} checks clean");
    }
}

#[test]
fn the_store_refusal_names_the_place_spellings_own_root() {
    // the repro's refusal keys on the root as the assignment spells it:
    // the primary label sits on the store's `p`, never the construction's
    let source = "fn main() -> int {\n  var p = P { c: cell[int](1), f: 0 }\n  p.f = 2\n  0\n}\n";
    let mut files = Files::new();
    let amb = files.add_source("ambient.ds", AMBIENT);
    let src = files.add_source("probe.ds", source);
    let asts = [
        parse(&files, amb).expect("the ambient parses"),
        parse(&files, src).expect("the probe parses"),
    ];
    let checked = type_check(&files, &asts);
    let [diag] = &checked.diags[..] else {
        panic!("one refusal: {:#?}", checked.diags);
    };
    let at = u32::try_from(source[2..].find("p.f").expect("the store's root") + 2).unwrap();
    let [label] = &diag.labels[..] else {
        panic!("one label: {:#?}", diag.labels);
    };
    assert_eq!(label.span.file.as_u32(), src.as_u32());
    assert_eq!(label.span.start, at);
    assert_eq!(label.span.end, at + 1);
    assert_eq!(label.label, "`mut` window over a cell");
}

#[test]
fn born_values_keep_their_window() {
    // a literal, a construction, and a minted case carry no caller
    // storage to be misled about: uniquely owned by construction
    for source in [
        "pub fn f() -> () {\n  list_push(list[page](), page { url: \"u\" })\n}\n",
        "pub fn f() -> () {\n  list_push([1, 2], 3)\n}\n",
    ] {
        assert_eq!(check(source), Vec::<String>::new(), "{source} checks clean");
    }
}

#[test]
fn bare_spellings_keep_their_gates() {
    // the const-binding refusal stands exactly as spelled before the
    // widening, bare or paren'd
    const REJECTED: &str = "DS3006 `a` is a `const` binding; a `mut` window needs a `var` receiver";
    assert_eq!(
        check("fn main() -> int {\n  const a = arena[int]()\n  touch(a)\n  0\n}\n"),
        [REJECTED],
    );
    // a paren never spells storage, so the peeling is a spelling
    // nicety, not an escape: the gate reads through it
    assert_eq!(
        check("fn main() -> int {\n  const a = arena[int]()\n  touch((a))\n  0\n}\n"),
        [REJECTED],
    );
    // the mutable spellings stay legal
    for source in [
        "fn main() -> int {\n  var a = arena[int]()\n  touch(a)\n  0\n}\n",
        "fn main() -> int {\n  var a = arena[int]()\n  touch((a))\n  0\n}\n",
    ] {
        assert_eq!(check(source), Vec::<String>::new(), "{source} checks clean");
    }
}

#[test]
fn gated_chains_still_flow_and_keep_the_assignment_parity() {
    const REJECTED: &str = "DS3006 `w` is a `const` binding; a `mut` window needs a `var` receiver";
    // a var root's chain keeps its window across both call spellings
    for source in [
        "fn main() -> int {\n  var w = W { a: arena[int]() }\n  const r = touch(w.a)\n  \
         w.a.insert(r)\n  0\n}\n",
        "fn main() -> int {\n  var w = W { a: arena[int]() }\n  w.a.insert(1)\n  const r = \
         touch(w.a)\n  0\n}\n",
    ] {
        assert_eq!(check(source), Vec::<String>::new(), "{source} checks clean");
    }
    // the assignment door's parity shape: the same const root refuses
    // the store exactly as it refuses the window
    assert_eq!(
        check(concat!(
            "fn main() -> int {\n",
            "  const w = W { a: arena[int]() }\n",
            "  w.a = arena[int]()\n",
            "  0\n",
            "}\n",
        )),
        [REJECTED],
    );
    // and the mutable root keeps the store
    assert_eq!(
        check(concat!(
            "fn main() -> int {\n",
            "  var w = W { a: arena[int]() }\n",
            "  w.a = arena[int]()\n",
            "  0\n",
            "}\n",
        )),
        Vec::<String>::new(),
    );
}
