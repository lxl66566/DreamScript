//! The list-literal and `list[t]()` constructor surface:
//! bidirectional element typing against an expected `list[t]`, the
//! mixed-element rejection, the empty literal's expected-type requirement,
//! the constructor's spelling rules, and the cross-spelling rejections.

use ds_check::type_check;
use ds_diag::Files;
use ds_parse::parse;

const AMBIENT: &str = concat!(
    "pub tag int\n",
    "pub tag string\n",
    "pub tag bool\n",
    "pub struct page { url: string }\n",
    "pub struct list[t]\n",
    "pub extern fn list_len[t] (xs: list[t]) -> int\n",
    "pub extern fn list_get[t] (xs: list[t], i: int) -> t | none\n",
    "pub extern fn list_push[t] (xs: mut list[t], x: t) -> ()\n",
    "pub struct map[k, v]\n",
    "pub extern fn map_set[k, v] (m: mut map[k, v], key: k, value: v) -> ()\n",
    "pub trait Copyable { }\n",
    "pub struct link: ~Copyable { slot: int }\n",
    "pub extern fn tweak (l: mut link) -> ()\n",
);

/// Type-checks `source` beside the list ambient, rendering every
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
fn literals_infer_elements_and_type_against_returns() {
    // inference without an expected type, containment against the declared
    // return, and the bidirectional read over the built list
    for source in [
        "pub fn f() -> list[int] {\n  [1, 2, 3]\n}\n",
        "pub fn f() -> list[string] {\n  [\"a\", \"b\"]\n}\n",
        "pub fn f() -> int {\n  const xs = [1, 2]\n  list_len(xs)\n}\n",
        "pub fn f() -> list[int] {\n  []\n}\n",
        "pub fn f() -> int {\n  const xs = list[int]()\n  list_len(xs)\n}\n",
        "pub fn f() -> int {\n  list_len(list[page]())\n}\n",
    ] {
        assert_eq!(check(source), Vec::<String>::new(), "{source} checks clean");
    }
}

#[test]
fn mixed_elements_report_at_the_offending_item() {
    // with an expected list[t]: the element misses the expected type
    assert_eq!(check("fn f() -> list[int] {\n  [1, \"a\"]\n}\n"), [
        "DS2001 `list element` has type `string`, not contained in `int`"
    ],);
    // without one: the first item fixes the type, the later item reports
    assert_eq!(check("const bad = [1, \"a\"]\n"), ["DS2001 list literal \
                                                    mixes element types: \
                                                    item 2 has type \
                                                    `string`, the first \
                                                    item `int`"],);
}

#[test]
fn the_empty_literal_needs_its_element_evidence() {
    // one diagnostic, no empty-initializer cascade
    assert_eq!(check("const bad = []\n"), ["DS2002 the empty list \
                                            literal needs an expected \
                                            `list[t]`; write `list[t]()` \
                                            for the explicit empty list"],);
}

#[test]
fn the_constructor_takes_no_arguments() {
    assert_eq!(check("const bad = list[int](1, 2)\n"), ["DS2001 the \
                                                         empty-list \
                                                         constructor \
                                                         takes no arguments; \
                                                         build with a \
                                                         list literal \
                                                         `[...]`"],);
}

#[test]
fn cross_spellings_reject_per_the_declaration() {
    // every type besides the list constructs per its own declaration
    assert_eq!(check("const bad = page[int]()\n"), ["DS2001 `page` \
                                                     constructs per its \
                                                     declaration, not by \
                                                     type application"],);
    // a value in the type-argument position keeps the resolver's word alone
    assert_eq!(check("const x = 1\nconst bad = list[x]()\n"), [
        "DS2004 unknown type `x`"
    ],);
    // a type application outside a call constructs nothing
    assert_eq!(check("const bad = list[int]\n"), ["DS2001 `list` is a \
                                                   type; the application \
                                                   `list[...]` \
                                                   constructs only in \
                                                   call position — \
                                                   `list[t]()`"],);
}

#[test]
fn list_push_rejects_const_receivers() {
    // the mut window is exclusive by spelling: a const binding may
    // alias its shared heap word, so both call spellings reject it
    const REJECTED: &str =
        "DS3006 `xs` is a `const` binding; a `mut` window needs a `var` receiver";
    assert_eq!(
        check("fn f() -> int {\n  const xs = [1]\n  xs.list_push(2)\n  list_len(xs)\n}\n"),
        [REJECTED],
    );
    assert_eq!(
        check("fn f() -> int {\n  const xs = [1]\n  list_push(xs, 2)\n  list_len(xs)\n}\n"),
        [REJECTED],
    );
    // a top-level const binding's body reads refuse at the value-use
    // door, one per read, and the mut-window face still follows at its
    // own receiver span
    assert_eq!(
        check("const xs = [1]\nfn f() -> int {\n  xs.list_push(2)\n  list_len(xs)\n}\n"),
        [
            "DS2067 `xs` is a top-level value; only functions and unit tags materialize at \
             package scope, so a member cannot read it",
            "DS2067 `xs` is a top-level value; only functions and unit tags materialize at \
             package scope, so a member cannot read it",
            REJECTED,
        ],
    );
}

#[test]
fn var_and_fresh_receivers_type_the_window() {
    // a var binding and a mut-window parameter carry the spelling's
    // exclusivity; a fresh rvalue is uniquely owned by construction
    for source in [
        "pub fn f() -> int {\n  var xs = [1]\n  xs.list_push(2)\n  list_len(xs)\n}\n",
        "pub fn f() -> int {\n  var xs = [1]\n  list_push(xs, 2)\n  list_len(xs)\n}\n",
        "pub fn fill(xs: mut list[int]) -> () {\n  xs.list_push(1)\n}\n",
        "pub fn f() -> () {\n  list_push(list[page](), page { url: \"u\" })\n}\n",
    ] {
        assert_eq!(check(source), Vec::<String>::new(), "{source} checks clean");
    }
}

#[test]
fn for_in_rejects_mut_windows_over_the_iterated_binding() {
    // the frozen entry count makes the body's own `mut` window over the
    // iterated binding misleading: every call spelling refuses, an
    // enclosing loop's iterable included
    const REJECTED: &str = "DS3007 `xs` is this loop's iterated binding; its element count froze \
                            at loop entry, so a `mut` window over it inside the body never joins \
                            this loop's walk";
    // the dot spelling over the iterated var
    assert_eq!(
        check(
            "fn f() -> int {\n  var xs = [1]\n  for x in xs {\n    xs.list_push(2)\n  }\n  \
             list_len(xs)\n}\n"
        ),
        [REJECTED],
    );
    // the free spelling
    assert_eq!(
        check(
            "fn f() -> int {\n  var xs = [1]\n  for x in xs {\n    list_push(xs, 2)\n  }\n  \
             list_len(xs)\n}\n"
        ),
        [REJECTED],
    );
    // a mut-mode parameter carries the same window at the call site
    assert_eq!(
        check(
            "pub fn fill(xs: mut list[int]) -> () {\n  for x in xs {\n    xs.list_push(1)\n  }\n             }\n"
        ),
        [REJECTED],
    );
    // the inner loop's body mutates the outer loop's iterable
    assert_eq!(
        check(
            "fn f() -> int {\n  var xs = [1]\n  var ys = [2]\n  for x in xs {\n    for y in ys \
             {\n      xs.list_push(y)\n    }\n  }\n  list_len(xs)\n}\n"
        ),
        [REJECTED],
    );
    // the map face refuses the same way
    assert_eq!(
        check(
            "fn f() -> () {\n  var m = map[string, int]()\n  for k in m {\n    map_set(m, k, \
             1)\n  }\n}\n"
        ),
        ["DS3007 `m` is this loop's iterated binding; its element count froze at loop entry, \
          so a `mut` window over it inside the body never joins this loop's walk"],
    );
    // a const iterable keeps its own receiver refusal: the window never
    // records, so DS3006 stands alone
    assert_eq!(
        check(
            "fn f() -> int {\n  const xs = [1]\n  for x in xs {\n    xs.list_push(2)\n  }\n  \
             list_len(xs)\n}\n"
        ),
        ["DS3006 `xs` is a `const` binding; a `mut` window needs a `var` receiver"],
    );
}

#[test]
fn for_in_keeps_reads_and_foreign_windows_free() {
    // the refusal names the iterated binding alone: reads over it, mut
    // windows over other bindings (an aliased var included — the frozen
    // count is the runtime guarantee), and windows past the loop stay
    // free
    for source in [
        "pub fn f() -> int {\n  var xs = [1]\n  var n = 0\n  for x in xs {\n    n += \
         list_len(xs)\n  }\n  n\n}\n",
        "pub fn f() -> int {\n  var xs = [1]\n  var ys = [2]\n  for x in xs {\n    \
         ys.list_push(x)\n  }\n  list_len(ys)\n}\n",
        "pub fn f() -> int {\n  var xs = [1]\n  var ys = xs\n  var n = 0\n  for x in xs {\n         \n    ys.list_push(x)\n    n += 1\n  }\n  n\n}\n",
        "pub fn f() -> int {\n  var xs = [1]\n  var n = 0\n  for x in xs {\n    n += x\n  }\n         \n  xs.list_push(2)\n  list_len(xs)\n}\n",
        "pub fn f() -> int {\n  var xs = [1]\n  var n = 0\n  for i in 0..3 {\n    \
         xs.list_push(i)\n    n += 1\n  }\n  n\n}\n",
    ] {
        assert_eq!(check(source), Vec::<String>::new(), "{source} checks clean");
    }
}

#[test]
fn linear_const_receivers_keep_their_linearity_proof() {
    // a `~Copyable` receiver cannot alias (copying is rejected), so a
    // const binding still feeds the mut window; the top-level spelling
    // of the binding never reaches the window question, its body read
    // refusing at the value-use door first
    assert_eq!(
        check("fn f() -> () {\n  const l = link { slot: 1 }\n  tweak(l)\n}\n"),
        Vec::<String>::new(),
    );
}

// The real stdlib ambient's member tier: the checked reads are inherent
// impl members there, the route the claiming-element gate keys on.

/// Checks one source against the real stdlib ambient alone: the ambient
/// is a package member registered before the user's sources, so no user
/// declaration may repeat its names in the same namespace.
fn check_ambient(source: &str) -> Vec<String> {
    let mut files = Files::new();
    let amb = files.add_source(ds_stdlib::AMBIENT_FILE, ds_stdlib::AMBIENT_SOURCE);
    let file = files.add_source("t.ds", source);
    let asts = [
        parse(&files, amb).unwrap_or_else(|d| panic!("ambient parses: {d:?}")),
        parse(&files, file).unwrap_or_else(|d| panic!("should parse: {d:?}")),
    ];
    type_check(&files, &asts)
        .diags
        .iter()
        .map(|d| format!("{} {}", d.code.as_str(), d.message))
        .collect()
}

/// The claiming element the reads pull on: a `~Copyable` struct with a
/// `deinit` body.
const CLAIMING: &str = concat!(
    "struct res: ~Copyable {\n",
    "  id: int\n",
    "  deinit { println(\"free ${self.id}\") }\n",
    "}\n",
);

#[test]
fn a_checked_read_over_a_claiming_element_refuses_at_the_call() {
    // `list.get`, `list.first`, and `map.get` answer `t | none`, the ok
    // side re-spanning the element's own words under the miss tag — a
    // deinit-carrying element's hook would fire at the read. No
    // copy-out or move-out member exists, so the read refuses at the
    // call's own span, naming the element type.
    let message = "DS3009 the checked read takes its `res` element out of the collection; a \
                   deinit-carrying element has no copy-out or move-out member, so the read cannot \
                   compose";
    for body in [
        concat!(
            "fn probe() -> int {\n",
            "  var xs = list[res]()\n",
            "  xs.push(res { id: 1 })\n",
            "  const cell = xs.get(0)\n",
            "  cell.ok((r: res) => r.id).err((_) => 0)\n",
            "}\n",
        ),
        concat!(
            "fn probe() -> int {\n",
            "  var xs = list[res]()\n",
            "  xs.push(res { id: 1 })\n",
            "  const cell = xs.first()\n",
            "  cell.ok((r: res) => r.id).err((_) => 0)\n",
            "}\n",
        ),
        concat!(
            "fn probe() -> int {\n",
            "  var m = map[string, res]()\n",
            "  m.set(\"k\", res { id: 1 })\n",
            "  const cell = m.get(\"k\")\n",
            "  cell.ok((r: res) => r.id).err((_) => 0)\n",
            "}\n",
        ),
    ] {
        assert_eq!(
            check_ambient(&format!("{CLAIMING}{body}")),
            [message],
            "{body}"
        );
    }
    // A member of another trait or an inherent spelling is not the
    // checked read; the gate keys the ambient's own reads alone.
    assert_eq!(
        check_ambient(&format!(
            "{CLAIMING}fn probe(r: res) -> int {{\n  r.id\n}}\n",
        )),
        Vec::<String>::new(),
    );
}

#[test]
fn a_checked_read_over_a_claimless_element_stays_clean() {
    // The hook fact, not the affine claim: a `~Copyable` element
    // without a `deinit` body reads out (no claim rides the ok side),
    // and a copyable element reads out as a copy.
    let nodeinit = "struct res: ~Copyable {\n  id: int\n}\n";
    let body = concat!(
        "fn probe() -> int {\n",
        "  var xs = list[res]()\n",
        "  xs.push(res { id: 1 })\n",
        "  const cell = xs.get(0)\n",
        "  cell.ok((r: res) => r.id).err((_) => 0)\n",
        "}\n",
    );
    assert_eq!(
        check_ambient(&format!("{nodeinit}{body}")),
        Vec::<String>::new()
    );
    let copyable = concat!(
        "fn probe() -> int {\n",
        "  var xs = list[int]()\n",
        "  xs.push(7)\n",
        "  const cell = xs.get(0)\n",
        "  cell.ok((r: int) => r).err((_) => 0)\n",
        "}\n",
    );
    assert_eq!(check_ambient(copyable), Vec::<String>::new());
    // A deinit-carrying element nested one struct deep composes the
    // claim and refuses the same way.
    let nested = concat!(
        "struct res: ~Copyable {\n  id: int\n  deinit { println(\"free ${self.id}\") }\n}\n",
        "struct wrap { held: res }\n",
    );
    let nested_body = concat!(
        "fn probe() -> int {\n",
        "  var xs = list[wrap]()\n",
        "  xs.push(wrap { held: res { id: 1 } })\n",
        "  const cell = xs.get(0)\n",
        "  cell.ok((r: wrap) => r.held.id).err((_) => 0)\n",
        "}\n",
    );
    assert_eq!(check_ambient(&format!("{nested}{nested_body}")), [
        "DS3009 the checked read takes its `wrap` element out of the collection; a \
         deinit-carrying element has no copy-out or move-out member, so the read cannot compose"
    ],);
}
