//! The caller-kind word's owning copy end to end: a `Raw` slot whose
//! runtime kind is the instantiation's fact is an ordinary owned count
//! word. The three mutable spellings —
//! a `var` binding, a `var` destructuring element, a `mut` parameter —
//! run over a scalar, a `Ref`-carrying type, and a `~Copyable` type with
//! a deinit, the hook firing exactly once at the unique death, in order,
//! the heap draining. The loop carry re-stores the variable across
//! iterations (each rollover dec consuming the replaced content's
//! count), a branch join dies from both arms, a cancel-cut drain fires
//! the cut frame's hook through the ledger, and the a2 repro (the fold
//! call whose receiver names a type variable) compiles and answers. The
//! source-ownership tier keeps its refusals: a consuming parameter
//! staged from a borrowed claim-carrying alias refuses at the staging
//! seam, and the union-extraction belt (a union member over a type
//! variable) keeps its refusal blaming the user's generic call site —
//! never the stdlib body's own spans.

use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::{LowerError, lower};
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

/// The shrunk core the bare harness resolves against: the scalars are
/// ambient declarations in the composed shape, so the probes declare
/// their own.
const CORE: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag bool\n",
    "tag byte\n",
    "tag oops\n",
    "trait Copyable { }\n",
    "extern fn println (msg: string) -> ()\n",
);

/// The shared `~Copyable` resource: one scalar word, its deinit the
/// observable the pins count.
const LEASE: &str = concat!(
    "struct lease: ~Copyable {\n",
    "  slot: int\n",
    "  deinit { println(\"release ${self.slot}\") }\n",
    "}\n",
);

/// The a2 repro's list surface plus the `show` face and the fold and zip
/// members the composed ambient serves: the generic body shapes the
/// ambient bodies lower — the fold's `var acc = init` and the zip's
/// union extraction over the member's clause variable.
const LIST: &str = concat!(
    "struct list[t]\n",
    "extern fn list_get[t] (xs: list[t], i: int) -> t | none\n",
    "trait show {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "impl show for int {\n",
    "  fn show(self) -> string { \"n=$self\" }\n",
    "}\n",
    "impl show for byte {\n",
    "  fn show(self) -> string { \"b\" }\n",
    "}\n",
    "impl[t] list[t] {\n",
    "  fn fold[r] (self, init: r, f: fn(r, t) -> r) -> r {\n",
    "    var acc = init\n",
    "    for x in self {\n",
    "      acc = f(acc, x)\n",
    "    }\n",
    "    acc\n",
    "  }\n",
    "  fn zip[r] (self, ys: list[r]) -> int {\n",
    "    var i = 0\n",
    "    for x in self {\n",
    "      match list_get(ys, i) {\n",
    "        none => { break }\n",
    "        y => { i = i + 1 }\n",
    "      }\n",
    "    }\n",
    "    i\n",
    "  }\n",
    "}\n",
);

/// Parse -> check -> lower; panics with the rendered diagnostics when an
/// earlier stage refuses.
fn lower_probe(name: &str, source: &str) -> ds_lower::Lowered {
    let mut files = Files::new();
    let id = files.add_source(format!("{name}.ds"), source);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the probe checks clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    lower(name, Hash128::compute(source.as_bytes()), &asts, &analyzed).expect("the probe lowers")
}

/// Runs one source end to end: the answer lands, the golden bytes print,
/// and the heap drains (the hook's dec keeps the dec-to-alloc pairing
/// balanced).
fn lands_with(name: &str, source: &str, stdout: &[u8]) {
    let lowered = lower_probe(name, source);
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    if let Some(reactor) = ds_vm::reactor::platform_default() {
        vm.install_reactor(reactor);
    }
    vm.capture_output();
    let got = vm.run(name, "main", &[]);
    assert_eq!(got, Ok(FrameAnswer::one(Value::I64(0))), "main lands");
    assert_eq!(vm.captured_output(), stdout, "the golden stdout");
    assert!(
        vm.objects().is_empty(),
        "the heap drains when the run ends ({} live)",
        vm.objects().len()
    );
}

/// Checks one source clean and asserts the lowering refuses naming
/// `expected`, its span pointing at `needle` — the blame pin: a refusal
/// minted inside a stdlib's generic ONE body renders against the user's
/// call site, never the declaring file's own spans.
fn refuses_at(source: &str, expected: &str, needle: &str) {
    let mut files = Files::new();
    let id = files.add_source("blame.ds", source);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "the surface checks clean: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let err = lower(
        "blame",
        Hash128::compute(source.as_bytes()),
        &asts,
        &analyzed,
    )
    .err()
    .expect("the probe refuses at lowering");
    assert!(
        err.to_string().contains(expected),
        "the refusal names the seam: {err}"
    );
    let LowerError::Unsupported { span, .. } = err else {
        panic!("the refusal is an unsupported shape");
    };
    let text = files.source(span.file).to_owned();
    let blamed = &text[span.start as usize..span.end as usize];
    assert!(
        blamed.contains(needle),
        "the refusal blames the user's site (blamed {blamed:?}): {err}"
    );
    assert!(
        !files.name(span.file).contains("ambient"),
        "the refusal never names the stdlib body: {err}"
    );
}

// ---- the three mutable spellings over three instantiations -----------------

/// The `var` binding over the type variable: an owning copy where the
/// source dies at the copy, the re-store's dec consuming the replaced
/// content, the hook firing once per `~Copyable` instance in
/// construction order.
#[test]
fn a_var_binding_over_the_variable_lands_over_three_kinds() {
    lands_with(
        "var_binding",
        &format!(
            "{CORE}{LEASE}fn hold[t] (move x: t, move z: t) -> int {{\n  var y = x\n  y = z\n  \
             0\n}}\nfn main() -> int {{\n  hold(7, 8)\n  hold(\"a\", \"b\")\n  hold(lease{{slot: \
             1}}, lease{{slot: 2}})\n  println(\"done\")\n  0\n}}\n"
        ),
        b"release 1\nrelease 2\ndone\n",
    );
}

/// The `var` destructuring element over the type variable: each
/// element's fresh slot copies through the widened counted-word test
/// (the `Ref | Raw` word the `var_tuple_elements` arms now share with
/// `widen_into`), the re-store decing the replaced content.
#[test]
fn a_var_destructuring_element_over_the_variable_lands_over_three_kinds() {
    lands_with(
        "var_split",
        &format!(
            "{CORE}{LEASE}fn split[t] (move x: t, move z: t) -> int {{\n  var (a, b) = (x, z)\n  \
             a = b\n  0\n}}\nfn main() -> int {{\n  split(7, 9)\n  split(\"c\", \"d\")\n  \
             split(lease{{slot: 5}}, lease{{slot: 6}})\n  println(\"done\")\n  0\n}}\n"
        ),
        b"release 5\nrelease 6\ndone\n",
    );
}

/// The `mut` parameter over the type variable: the re-storable slot runs
/// the same owning copy. The `move` argument's claim fires at the
/// callee's scope end (its bind-time registration), the re-stored
/// window's own incoming claim staying with the caller's staging word —
/// the owner's death landing at the caller's frame exit, after the
/// body's own prints — the staging discipline, each instance
/// exactly once.
#[test]
fn a_mut_parameter_over_the_variable_lands_over_three_kinds() {
    lands_with(
        "mut_window",
        &format!(
            "{CORE}{LEASE}fn win[t] (mut x: t, move z: t) -> int {{\n  x = z\n  0\n}}\nfn main() \
             -> int {{\n  win(lease{{slot: 3}}, lease{{slot: 4}})\n  win(1, 2)\n  win(\"p\", \
             \"q\")\n  println(\"done\")\n  0\n}}\n"
        ),
        b"release 4\ndone\nrelease 3\n",
    );
}

// ---- the loop carry and the branch join ------------------------------------

/// The loop carry: the variable re-stored across iterations decs as
/// rollover — each iteration's `store_over` consumes the replaced
/// content's count, the final content dying past the loop — balanced
/// over the `Ref` instantiation, where a missed rollover dec strands a
/// count and a doubled one frees early.
#[test]
fn the_loop_carry_decs_as_rollover() {
    lands_with(
        "loop_carry",
        &format!(
            "{CORE}fn loopstr[t] (move x: t, r: t, n: int) -> int {{\n  var y = x\n  var i = 0\n  \
             while i < n {{\n    y = r\n    i = i + 1\n  }}\n  i\n}}\nfn main() -> int {{\n  \
             loopstr(\"s\", \"r\", 2)\n  loopstr(\"t\", \"u\", 9)\n  println(\"done\")\n  0\n}}\n"
        ),
        b"done\n",
    );
}

/// The branch-join death: both arms re-store the variable, the join's
/// intersection keeps the slot's owned entry, and each arm's extra
/// argument dies inside its arm — every `~Copyable` instance firing
/// exactly once, the never-stored one at the scope end beside the
/// stored one.
#[test]
fn the_branch_join_dies_from_both_arms() {
    lands_with(
        "branch_join",
        &format!(
            "{CORE}{LEASE}fn join[t] (move x: t, move r: t, move s: t, c: bool) -> int {{\n  var \
             y = x\n  if c {{\n    y = r\n  }} else {{\n    y = s\n  }}\n  0\n}}\nfn main() -> \
             int {{\n  join(lease{{slot: 7}}, lease{{slot: 8}}, lease{{slot: 9}}, true)\n  \
             join(lease{{slot: 10}}, lease{{slot: 11}}, lease{{slot: 12}}, false)\n  \
             println(\"done\")\n  0\n}}\n"
        ),
        b"release 7\nrelease 9\nrelease 8\nrelease 10\nrelease 11\nrelease 12\ndone\n",
    );
}

// ---- the cancel-cut drain --------------------------------------------------

/// A cancel-cut drain: the losing racer's parked frame holds a
/// caller-kind word and a `~Copyable` value beside it — the teardown
/// walk fires the value's hook exactly once through the claim ledger's
/// drain and releases the variable's count, the heap draining whole.
#[test]
fn the_cancel_cut_drain_fires_the_kept_frames_once() {
    lands_with(
        "cut_drain",
        &format!(
            "{CORE}{LEASE}tag timed_out\nextern fn timeout[t] (n: int, f: fn() -> t) -> t | timed_out\nextern fn sleep (n: int) -> ()\nfn parker[t] (move x: t, move l: lease) -> int {{\n  var y = x\n  y = x\n  sleep(1000000000)\n  0\n}}\nfn main() -> int {{\n  const r = timeout(2000000, () => parker(\"held\", lease{{slot: 5}}))\n  match r {{\n    timed_out => println(\"cut\")\n    v => println(\"kept\")\n  }}\n  sleep(2000000)\n  println(\"done\")\n  0\n}}\n"
        ),
        b"release 5\ncut\ndone\n",
    );
}

// ---- the a2 repro ----------------------------------------------------------

/// The a2 card's repro end to end: the fold call whose receiver names
/// the enclosing body's type variable compiles — the fold ONE body
/// lowers its `var acc = init` as the owning copy — and the concrete
/// call answers per shape.
#[test]
fn the_a2_fold_repro_compiles_and_answers() {
    lands_with(
        "a2_fold",
        &format!(
            "{CORE}{LIST}fn tally[t: show] (xs: list[t]) -> string {{\n  xs.fold(\"\", (acc, x) \
             => \"${{acc}}${{x.show()}}\")\n}}\nfn main() -> int {{\n  const xs = [1, 2, 3]\n  \
             println(tally(xs))\n  0\n}}\n"
        ),
        b"n=1n=2n=3\n",
    );
}

/// The zip half of the same repro: the call's receiver names the
/// enclosing body's type variable, its member body extracts a union over
/// that variable (`list_get(ys, i)`), and the generic caller compiles.
/// The concrete spelling of the same call answers beside it, and a
/// second shape over the same word span but a different union payload
/// (`int` beside `byte`) answers its own body: the instance key carries
/// the nested dispatch's precise type, so neither shape bakes the
/// other's union layout into its call.
#[test]
fn the_a2_zip_repro_compiles_and_answers() {
    lands_with(
        "a2_zip",
        &format!(
            "{CORE}{LIST}fn paired[t: show] (xs: list[t], ys: list[t]) -> int {{\n  \
             xs.zip(ys)\n}}\nfn main() -> int {{\n  const a = [1, 2, 3]\n  const b = [4, 5]\n  \
             println(\"${{paired(a, b)}}\")\n  println(\"${{a.zip(b)}}\")\n  const y = [b'a', \
             b'b']\n  println(\"${{paired(y, y)}}\")\n  0\n}}\n"
        ),
        b"2\n2\n2\n",
    );
}

/// The same zip shape inside a generic impl member's body: the member's
/// receiver names the impl's head variable, and the sites entering the
/// member over two concrete heads answer their own nested dispatch.
#[test]
fn the_a2_member_zip_repro_compiles_and_answers() {
    lands_with(
        "a2_member_zip",
        &format!(
            "{CORE}{LIST}struct bag[t] {{ items: list[t] }}\nimpl[t: show] bag[t] {{\n  fn \
             paired(self, ys: list[t]) -> int {{\n    self.items.zip(ys)\n  }}\n}}\nfn main() -> \
             int {{\n  const a: bag[int] = bag {{ items: [1, 2, 3] }}\n  const b: bag[int] = bag \
             {{ items: [4, 5] }}\n  println(\"${{a.paired([6, 7])}}\")\n  \
             println(\"${{b.paired([8])}}\")\n  0\n}}\n"
        ),
        b"2\n1\n",
    );
}

// ---- the source-ownership tier keeps its gate ------------------------------

/// A consuming parameter staged from a borrowed claim-carrying alias:
/// the callee's bind-time claim would mint a phantom beside the owner's
/// (two fires for one instance), so the staging seam refuses — the
/// source-ownership tier's lowering twin, the checker's linearity gate
/// claim-class-blind through the variable.
#[test]
fn a_consuming_parameter_staged_from_a_borrowed_claim_refuses() {
    refuses_at(
        &format!(
            "{CORE}{LEASE}fn two[t] (move x: t, move z: t) -> int {{\n  0\n}}\nfn hit[t] (x: t) \
             -> int {{\n  two(x, x)\n}}\nfn main() -> int {{\n  hit(lease{{slot: 1}})\n  0\n}}\n"
        ),
        "a consuming parameter staged from a borrowed claim-carrying value",
        "x",
    );
}

// ---- the union-extraction belt keeps its tier -------------------------------

/// The runtime-evidence tier keeps its declaration-side ONE body: a
/// generic trait impl's member body that dispatches a member on its own
/// head variable demands that member's body for the evidence chain, and
/// a union extraction over the head variable has no static payload span
/// there — the per-shape instances every entering site plans do not
/// lift it. The refusal names the tier, its blame at the user's own
/// text and never the stdlib body's spans.
#[test]
fn the_union_extraction_belt_refuses_blaming_the_user_site() {
    refuses_at(
        &format!(
            "{CORE}struct list[t]\nextern fn list_get[t] (xs: list[t], i: int) -> t | none\ntrait \
             shows {{\n  fn show(self) -> string\n}}\nimpl shows for int {{\n  fn show(self) -> \
             string {{ \"n\" }}\n}}\nimpl [t: shows] shows for list[t] {{\n  fn show(self) -> \
             string {{\n    match list_get(self, 0) {{\n      none => {{ \"l\" }}\n      v => {{ \
             v.show() }}\n    }}\n  }}\n}}\nfn enter[t: shows] (xs: list[t]) -> string {{ \
             xs.show() }}\nfn main() -> int {{\n  println(enter([1]))\n  0\n}}\n"
        ),
        "a union member over a type variable",
        "list_get(self, 0)",
    );
}
