//! The generic-impl runtime-evidence seam's honest boundaries: the shapes
//! whose runtime dispatch or runtime word has no contract refuse naming
//! exactly the seam they need — a checked
//! read inside a body the evidence chain demands (no entering shape pins
//! it) keeps its belt, and the overwrite-contract family (a var binding,
//! a var destructuring element, and a mut parameter over a type variable)
//! lowers as owning copies over caller-kind words — the tests below
//! run them. Every spelling
//! fires where the ONE Raw-word body lowers — the free generic `enter`
//! fn naming the impl's variable — while a concrete site's per-shape
//! instance lowers the same written shapes over the substituted concrete
//! words (the member parameter over the impl's variable lands in every
//! mode).
//! A receiver unioning the
//! variable across match branches refuses earlier, at checking, through
//! the surface's uniform coherence rule — no single instance serves a
//! union — while a concrete-members join records its member-keyed table
//! and keeps the lowering tier's one-word belt; the just-inside shapes (the
//! same-variable join, the concrete checked read inside the body, a mut
//! parameter over the impl head's application) land and run. The
//! transitive shapes the evidence-chain objects lift (a chain of any
//! depth, a serving body demanding several or different members —
//! directly, through a value-site lambda, a spawned subtree, or a
//! callee) run in `transitive_impl_e2e.rs`; the spawned-child crossing
//! runs in `spawn_evidence_e2e.rs`; a callee demand inside a generic
//! body (coinciding with the frame's own staged pair or lone) runs in
//! `inherent_impl_evidence_e2e.rs` and the landing test below; the free
//! generic fn's calls run in `free_generic_e2e.rs`.

use ds_check::analyze;
use ds_diag::{Files, human};
use ds_lower::{LowerError, lower};
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

/// The shared trait story: two monomorphic member bodies and one generic
/// impl over `list[t]` whose body iterates its elements, so a probe can
/// append statements inside the loop or call sites after the impl.
const TRAIT_STORY: &str = concat!(
    "tag int\n",
    "tag string\n",
    "struct list[t]\n",
    "extern fn println (s: string) -> ()\n",
    "extern fn list_map[t, r] (xs: list[t], f: fn(t) -> r) -> list[r]\n",
    "extern fn list_first[t] (xs: list[t]) -> t | none\n",
    "trait shows {\n",
    "  fn show(self) -> string\n",
    "}\n",
    "impl shows for int {\n",
    "  fn show(self) -> string { \"n\" }\n",
    "}\n",
    "impl shows for string {\n",
    "  fn show(self) -> string { \"s\" }\n",
    "}\n",
    "impl [t: shows] shows for list[t] {\n",
    "  fn show(self) -> string {\n",
    "    var acc = \"l\"\n",
    "    for x in self {\n",
    "      BODY",
    "    }\n",
    "    acc\n",
    "  }\n",
    "}\n",
);

/// Builds a source with `BODY` statements inside the loop.
fn loop_body(body: &str) -> String {
    TRAIT_STORY.replace("BODY", body)
}

/// One loop-body story plus the drive reaching the body's ONE Raw-word
/// lowering: a free generic fn's site names the impl's own variable, so
/// the member body lowers over its variables' Raw words and the
/// probe's doors fire. A concrete main-site drive (`[1].show()`) enters
/// a per-shape instance instead, where the same written shapes lower
/// over the substituted concrete words and run.
fn driven_story(body: &str) -> String {
    format!(
        "{}\n{}",
        loop_body(body),
        concat!(
            "fn enter[t: shows] (xs: list[t]) -> string { xs.show() }\n",
            "fn main() -> int {\n",
            "  println(enter([1]))\n",
            "  0\n",
            "}\n",
        )
    )
}

/// Checks one source clean and asserts the lowering refuses with the
/// expected seam named.
fn refuses_with(source: &str, expected: &str) {
    let mut files = Files::new();
    let id = files.add_source("refusal.ds", source);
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
    let Err(err) = lower(
        "refusal",
        Hash128::compute(source.as_bytes()),
        &asts,
        &analyzed,
    ) else {
        panic!("the shape must refuse at lowering")
    };
    assert!(
        matches!(err, LowerError::Unsupported { .. }),
        "an unsupported boundary: {err}"
    );
    assert!(
        err.to_string().contains(expected),
        "the refusal names the seam: {err}"
    );
}

/// A mutable binding over the impl's type variable re-stores through the
/// owning copy: the copy incs the
/// caller-kind word where the source outlives it and the re-store's
/// `store_over` decs the replaced content, both kind-checked at the
/// runtime word. The door fires where the ONE Raw-word body lowers (the
/// enter drive) and a concrete site's instance lowers the same written
/// shapes over the substituted words.
#[test]
fn a_mutable_binding_over_the_type_variable_lands() {
    lands_and_runs(
        &driven_story(concat!(
            "      var y = x\n",
            "      y = x\n",
            "      acc = \"${acc}\"\n",
        )),
        b"l\n",
    );
}

/// A multi-word instantiation at a generic-impl dispatch (the P0 review
/// repro): the entering site substitutes the pair's variable with a
/// two-word struct, while the body's nested dispatch stages the
/// variable's single runtime word — before the guard, the serving body's
/// `self` silently took its missing word from a staged evidence rider (a
/// function-table index read as a field). The checker's wide dispatch
/// gate owns the boundary now and refuses at checking; the lowerer's
/// per-site guard stays defense-in-depth behind it. The concrete
/// spelling (iterating `list[point]` directly) lowers honestly through
/// the stride-aware element span and runs in `multiword_instantiation_e2e`.
#[test]
fn a_multi_word_instantiated_pair_variable_refuses() {
    let source = format!(
        "{}\n{}",
        concat!(
            "tag int\n",
            "tag string\n",
            "struct list[t]\n",
            "struct point { x: int, y: int }\n",
            "extern fn println (s: string) -> ()\n",
            "extern fn str_int (x: int) -> string\n",
            "trait sums {\n",
            "  fn sum(self) -> int\n",
            "}\n",
            "impl sums for point {\n",
            "  fn sum(self) -> int { self.x + self.y }\n",
            "}\n",
            "impl [u: sums] sums for list[u] {\n",
            "  fn sum(self) -> int {\n",
            "    var acc = 0\n",
            "    for e in self {\n",
            "      acc = acc + e.sum()\n",
            "    }\n",
            "    acc\n",
            "  }\n",
            "}\n",
        ),
        concat!(
            "fn main() -> int {\n",
            "  println(str_int([point { x: 1, y: 2 }, point { x: 3, y: 4 }].sum()))\n",
            "  0\n",
            "}\n",
        )
    );
    lands_and_runs(&source, b"10\n");
}

/// A checked read whose ok/none union would carry the variable's runtime
/// word as a payload: the union's payload region has no static shape for
/// it.
#[test]
fn a_checked_read_spanning_the_variable_word_refuses() {
    refuses_with(
        &driven_story("      const y = list_first(self)\n      acc = \"${acc}\""),
        "a union member over a type variable",
    );
}

/// The belt is total over the union shape's construction: a match whose
/// arms read no payload still needs the union's layout (the tag decision
/// and the payload region's width differ per solved shape), so the
/// payload-free-armed spelling refuses exactly where the payload-reading
/// one does.
#[test]
fn the_union_shape_refuses_even_when_no_arm_reads_the_payload() {
    let body = concat!(
        "      const y = match list_first(self) {\n",
        "        none => { \"e\" }\n",
        "        _ => { \"f\" }\n",
        "      }\n",
        "      acc = \"${y}\"",
    );
    refuses_with(&driven_story(body), "a union member over a type variable");
}

/// The refusal names the ONE-body contract and the remedies: the shared
/// body lowers once for every entering shape (no entering shape pins the
/// union's layout), and the spelled escapes are keeping the union whole
/// (the unwrap family or a trait-member call on the variable) or
/// narrowing it where the shape is concrete (at the caller, or in
/// distinct concrete impl bodies).
#[test]
fn the_refusal_names_the_one_body_contract_and_the_remedies() {
    refuses_with(
        &driven_story("      const y = list_first(self)\n      acc = \"${acc}\""),
        "the shared ONE Raw-word body that every runtime-evidence dispatch enters",
    );
    refuses_with(
        &driven_story("      const y = list_first(self)\n      acc = \"${acc}\""),
        "keep the union whole (the unwrap family or a trait-member call on the variable crosses \
         it as one Raw word)",
    );
    refuses_with(
        &driven_story("      const y = list_first(self)\n      acc = \"${acc}\""),
        "narrow it where the shape is concrete, at the caller or in distinct concrete impl bodies",
    );
}

/// A call into a generic inherent member from inside another generic
/// body: the site's record is the runtime form, so its words read the
/// enclosing frame's evidence slots by the callee's own demand — the
/// demand walk collects callee-body demands (the checker's per-call
/// record answering each demanded bound under the site's substitution),
/// so the calling frame stages the slot the entering site reads. A
/// callee demand coinciding with a pair the frame already stages rode
/// the shared slot before (pinned in `inherent_impl_evidence_e2e.rs`);
/// the lone spelling lands the same way now.
#[test]
fn an_inherent_call_into_a_generic_body_from_inside_one_lands() {
    let source = format!(
        "{}{}\n",
        loop_body(""),
        concat!(
            "impl [t: shows] list[t] {\n",
            "  fn describe(self) -> string {\n",
            "    var acc = \"d\"\n",
            "    for x in self {\n",
            "      acc = \"${acc}${x.show()}\"\n",
            "    }\n",
            "    acc\n",
            "  }\n",
            "  fn wrap(self) -> string { self.describe() }\n",
            "}\n",
            "fn main() -> int {\n",
            "  println([1].wrap())\n",
            "  0\n",
            "}\n",
        )
    );
    lands_and_runs(&source, b"dn\n");
}

/// One checker-refusal probe: the surface refuses at checking, so no
/// lowering question arises — the diag names the trait and the joined
/// type (a minted variable renders as its unique `$name#n` spelling).
fn checker_refuses_with(source: &str, expected: &str) {
    let mut files = Files::new();
    let id = files.add_source("refusal.ds", source);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
    let rendered: String = analyzed
        .checked
        .diags
        .iter()
        .map(|diag| human(diag, &files))
        .collect();
    assert!(
        analyzed
            .checked
            .diags
            .iter()
            .any(|diag| human(diag, &files).contains(expected)),
        "the checker refuses naming the boundary: {rendered}"
    );
}

/// One landing probe: the source checks clean, lowers, round-trips
/// through the writer, installs, and its `main` runs to 0 printing
/// `stdout` — the positive side of a refusal boundary.
fn lands_and_runs(source: &str, stdout: &[u8]) {
    let mut files = Files::new();
    let id = files.add_source("refusal.ds", source);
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
    let lowered = lower(
        "refusal",
        Hash128::compute(source.as_bytes()),
        &asts,
        &analyzed,
    )
    .expect("the shape lowers");
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the writer's output round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    vm.capture_output();
    assert_eq!(
        vm.run("refusal", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "main lands"
    );
    assert_eq!(vm.captured_output(), stdout, "the run prints its golden");
}

/// A receiver unioning the impl's type variable across match branches:
/// the checker's coherence rule owns this boundary — the joined type
/// has no single instance to dispatch through, exactly like a union of
/// concrete members at any site. The refusal lands at checking, before
/// any lowering question; the lowerer's per-branch guard (naming the
/// same boundary) stays defense-in-depth behind it.
#[test]
fn a_receiver_unioning_the_variable_across_branches_refuses_at_checking() {
    checker_refuses_with(
        &driven_story(concat!(
            "      const b = 2\n",
            "      const j = match b {\n",
            "        1 => x\n",
            "        _ => 2\n",
            "      }\n",
            "      acc = j.show()",
        )),
        "no instance of `shows` for",
    );
}

/// The same rule at a concrete site, one tier down: the checker records
/// the member-keyed table (each member has its own impl item) and the
/// show dispatch's keyed-union gate refuses at the check — `int | string`
/// spans the tag word plus a payload word, more than the single receiver
/// word the keyed chain stages. The lowerer's own belt guard stays
/// pinned by the free-generic faces this gate does not cover.
#[test]
fn a_union_of_concrete_members_refuses_at_the_check_gate() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "extern fn println (s: string) -> ()\n",
        "trait shows {\n",
        "  fn show(self) -> string\n",
        "}\n",
        "impl shows for int {\n",
        "  fn show(self) -> string { \"n\" }\n",
        "}\n",
        "impl shows for string {\n",
        "  fn show(self) -> string { \"s\" }\n",
        "}\n",
        "fn main() -> int {\n",
        "  const b = 2\n",
        "  const j = match b {\n",
        "    1 => 1\n",
        "    _ => \"s\"\n",
        "  }\n",
        "  println(j.show())\n",
        "  0\n",
        "}\n",
    );
    let mut files = Files::new();
    let id = files.add_source("refusal.ds", source);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
    let diags: Vec<String> = analyzed
        .checked
        .diags
        .iter()
        .map(|diag| format!("{} {}", diag.code.as_str(), diag.message))
        .collect();
    assert_eq!(
        diags.len(),
        1,
        "the gate carries the one refusal: {diags:?}"
    );
    assert!(
        diags[0].starts_with("DS2001 `show` over the union refuses")
            && diags[0].contains("spans a tag word beside its payload"),
        "the keyed-union gate names the receiver's span: {diags:?}"
    );
}

/// The just-inside side: a match joining the same variable in both
/// branches stays that variable, so the dispatched call resolves
/// through the frame's evidence slots and the run lands.
#[test]
fn the_join_of_the_same_variable_stays_the_variable_and_dispatches() {
    lands_and_runs(
        &driven_story(concat!(
            "      const b = 2\n",
            "      const j = match b {\n",
            "        1 => x\n",
            "        _ => x\n",
            "      }\n",
            "      acc = j.show()",
        )),
        b"n\n",
    );
}

/// The checked read over the type-variable element (the list spelling):
/// the ok/none union would carry the variable's runtime word as a
/// payload, and no static shape spans it — the refusal names the
/// runtime-reflection seam.
#[test]
fn a_checked_read_over_the_type_variable_element_refuses() {
    let source = driven_story("      const y = self.list_get(0)\n      acc = acc");
    let source = source.replacen(
        "trait shows {",
        "extern fn list_get[t] (xs: list[t], i: int) -> t | none\ntrait shows {",
        1,
    );
    refuses_with(&source, "a runtime reflection table is the seam");
}

/// The same checked read over the map's value type variable lands when
/// entering shapes pin the body: the map impl is no evidence demand's
/// target, so the concrete site plans its per-shape instance and the
/// substituted ok/none union lowers over the concrete payload.
#[test]
fn a_map_checked_read_over_a_type_variable_value_lands() {
    lands_and_runs(
        concat!(
            "tag int\n",
            "tag string\n",
            "struct map[k, v]\n",
            "extern fn println (s: string) -> ()\n",
            "extern fn map_get[k, v] (m: map[k, v], key: k) -> v | none\n",
            "trait shows {\n",
            "  fn show(self) -> string\n",
            "}\n",
            "impl shows for int {\n",
            "  fn show(self) -> string { \"n\" }\n",
            "}\n",
            "impl [t: shows] shows for map[int, t] {\n",
            "  fn show(self) -> string {\n",
            "    const y = self.map_get(0)\n",
            "    \"m\"\n",
            "  }\n",
            "}\n",
            "extern fn map_set[k, v] (m: mut map[k, v], key: k, value: v) -> ()\n",
            "fn enter[v: shows] (m: map[int, v]) -> string { m.show() }\n",
            "fn main() -> int {\n",
            "  var m = map[int, int]()\n",
            "  map_set(m, 1, 2)\n",
            "  println(enter(m))\n",
            "  0\n",
            "}\n",
        ),
        b"m\n",
    );
}

/// The just-inside side: the same checked reads over concrete elements
/// inside the generic body land — the seam is the type-variable element
/// alone, not the generic body.
#[test]
fn the_checked_read_over_concrete_elements_inside_the_body_lands() {
    let source = driven_story(concat!(
        "      const w = unwrap_or(list_get([1, 2], 0), 9)\n",
        "      acc = \"${w}\"",
    ));
    let source = source.replacen(
        "trait shows {",
        concat!(
            "extern fn list_get[t] (xs: list[t], i: int) -> t | none\n",
            "extern fn unwrap_or[t] (x: t?, y: t) -> t\n",
            "trait shows {",
        ),
        1,
    );
    lands_and_runs(&source, b"1\n");
}

/// A var destructuring element over the type variable: the element's
/// fresh slot copies through the widened counted-word test (a `Ref | Raw`
/// word inc's at the copy, the re-store decs the replaced content), the
/// same owning copy the plain var binding takes.
#[test]
fn a_var_destructuring_element_over_the_type_variable_lands() {
    lands_and_runs(
        &driven_story(concat!(
            "      var (a, b) = (x, 2)\n",
            "      a = x\n",
            "      acc = acc",
        )),
        b"l\n",
    );
}

/// A mut parameter over the type variable — the lambda spelling: the
/// re-storable slot runs the same owning copy, the reassignment decs the
/// replaced content by the word's runtime kind.
#[test]
fn a_mut_parameter_over_the_type_variable_lands() {
    lands_and_runs(
        &driven_story(concat!(
            "      const f = (mut x: t) => x\n",
            "      acc = acc",
        )),
        b"l\n",
    );
}

/// An impl member's parameter over the bare variable lands in every
/// mode: a concrete site's per-shape instance binds the parameter's
/// substituted words, and the ONE Raw-word body a variable-written
/// receiver enters carries the parameter as one Raw word — the
/// free-generic shape. The mut clause re-stores through the same owning
/// copy in the ONE body and in the instance; its parameter opens a `mut`
/// window over the argument, so the generic caller passes a mutable root.
#[test]
fn an_impl_member_parameter_over_the_variable_lands_in_every_mode() {
    lands_and_runs(
        concat!(
            "tag int\n",
            "tag string\n",
            "struct list[t]\n",
            "extern fn println (s: string) -> ()\n",
            "trait shows {\n",
            "  fn show(self) -> string\n",
            "}\n",
            "impl shows for int {\n",
            "  fn show(self) -> string { \"n\" }\n",
            "}\n",
            "impl [t: shows] shows for list[t] {\n",
            "  fn show(self) -> string { \"l\" }\n",
            "}\n",
            "impl [t: shows] list[t] {\n",
            "  fn pick(self, x: t, y: t) -> t { y }\n",
            "}\n",
            "fn enter[t: shows] (xs: list[t], x: t, y: t) -> t { xs.pick(x, y) }\n",
            "fn main() -> int {\n",
            "  println([1].pick(2, 3).show())\n",
            "  println(enter([1], 2, 3).show())\n",
            "  0\n",
            "}\n",
        ),
        b"n\nn\n",
    );
    lands_and_runs(
        concat!(
            "tag int\n",
            "tag string\n",
            "struct list[t]\n",
            "extern fn println (s: string) -> ()\n",
            "trait shows {\n",
            "  fn show(self) -> string\n",
            "}\n",
            "impl shows for int {\n",
            "  fn show(self) -> string { \"n\" }\n",
            "}\n",
            "impl [t: shows] shows for list[t] {\n",
            "  fn show(self) -> string { \"l\" }\n",
            "}\n",
            "impl [t: shows] list[t] {\n",
            "  fn bump(self, mut x: t, y: t) -> t {\n",
            "    x = y\n",
            "    x\n",
            "  }\n",
            "}\n",
            "fn enter[t: shows] (xs: list[t], mut x: t, y: t) -> t { xs.bump(x, y) }\n",
            "fn main() -> int {\n",
            "  println(enter([1], 2, 3).show())\n",
            "  0\n",
            "}\n",
        ),
        b"n\n",
    );
    lands_and_runs(
        concat!(
            "tag int\n",
            "tag string\n",
            "struct list[t]\n",
            "extern fn println (s: string) -> ()\n",
            "trait shows {\n",
            "  fn show(self) -> string\n",
            "}\n",
            "impl shows for int {\n",
            "  fn show(self) -> string { \"n\" }\n",
            "}\n",
            "impl [t: shows] shows for list[t] {\n",
            "  fn show(self) -> string { \"l\" }\n",
            "}\n",
            "impl [t: shows] list[t] {\n",
            "  fn bump(self, mut x: t, y: t) -> t {\n",
            "    x = y\n",
            "    x\n",
            "  }\n",
            "}\n",
            "fn main() -> int {\n",
            "  println([1].bump(2, 3).show())\n",
            "  0\n",
            "}\n",
        ),
        b"n\n",
    );
}

/// The just-inside side: a mut parameter over the impl head's
/// application (a concrete `list[t]` word, not the bare variable)
/// re-stores through the runtime dispatch and the run lands.
#[test]
fn a_mut_parameter_over_the_impl_head_application_lands() {
    lands_and_runs(
        concat!(
            "tag int\n",
            "tag string\n",
            "struct list[t]\n",
            "extern fn println (s: string) -> ()\n",
            "trait shows {\n",
            "  fn show(self) -> string\n",
            "  fn replace (self, mut other: Self) -> Self\n",
            "}\n",
            "impl shows for int {\n",
            "  fn show(self) -> string { \"n\" }\n",
            "  fn replace (self, mut other: Self) -> Self { other }\n",
            "}\n",
            "impl [t: shows] shows for list[t] {\n",
            "  fn show(self) -> string {\n",
            "    var acc = \"l\"\n",
            "    for x in self {\n",
            "      acc = x.show()\n",
            "    }\n",
            "    acc\n",
            "  }\n",
            "  fn replace (self, mut other: Self) -> Self { other }\n",
            "}\n",
            "fn main() -> int {\n",
            "  println([1].replace([2]).show())\n",
            "  0\n",
            "}\n",
        ),
        b"n\n",
    );
}

/// A mut parameter over a type variable inside a free generic fn lowers
/// through the owning copy: a
/// site entering from inside a generic body that lowers over its
/// variables' Raw words (a generic impl member's body) targets that
/// ONE body, whose mut parameter is one re-storable Raw slot; a
/// concrete entering site plans an instance whose mut parameter reads
/// the substituted concrete words, and the uncalled declaration plans
/// nothing at all.
#[test]
fn a_mut_parameter_over_a_variable_in_the_one_body_lands() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "struct list[t]\n",
        "extern fn println (s: string) -> ()\n",
        "trait shows {\n",
        "  fn show(self) -> string\n",
        "}\n",
        "impl shows for int {\n",
        "  fn show(self) -> string { \"n\" }\n",
        "}\n",
        "fn keep[t: shows] (mut x: t) -> t { x }\n",
        "impl [t: shows] shows for list[t] {\n",
        "  fn show(self) -> string {\n",
        "    var v = self\n",
        "    keep(v)\n",
        "    \"l\"\n",
        "  }\n",
        "}\n",
        "fn enter[t: shows] (xs: list[t]) -> string { xs.show() }\n",
        "fn main() -> int {\n",
        "  println(enter([1]))\n",
        "  0\n",
        "}\n",
    );
    lands_and_runs(source, b"l\n");
}

/// The uncalled declaration stays inert the honest way: no site entered
/// it, so the plan holds neither an instance nor a ONE body, and the
/// module's table carries nothing for the fn — the run never reaches
/// it.
#[test]
fn an_uncalled_free_generic_fn_lowers_nothing() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "extern fn println (s: string) -> ()\n",
        "trait shows {\n",
        "  fn show(self) -> string\n",
        "}\n",
        "impl shows for int {\n",
        "  fn show(self) -> string { \"n\" }\n",
        "}\n",
        "fn show_it[t: shows] (x: t) -> string { x.show() }\n",
        "fn main() -> int {\n",
        "  println(\"m\")\n",
        "  0\n",
        "}\n",
    );
    let mut files = Files::new();
    let id = files.add_source("inert.ds", source);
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
    let lowered = lower(
        "inert",
        Hash128::compute(source.as_bytes()),
        &asts,
        &analyzed,
    )
    .expect("the uncalled declaration plans nothing");
    assert!(
        lowered
            .functions()
            .iter()
            .all(|name| name != "show_it" && !name.starts_with("show_it@")),
        "neither a ONE body nor an instance emits: {:?}",
        lowered.functions()
    );
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the writer's output round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the uncalled body installs");
    let mut vm = Vm::new(registry);
    vm.capture_output();
    assert_eq!(
        vm.run("inert", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "the uncalled body never touches the run"
    );
    assert_eq!(vm.captured_output(), b"m\n");
}

/// The local-lambda door: a generic lambda inside a body refuses at its
/// binding before any parameter question — the second reachable entry,
/// so no spelling stages a mut-over-variable parameter word today.
#[test]
fn a_local_generic_lambda_refuses_at_its_binding() {
    refuses_with(
        concat!(
            "tag int\n",
            "tag string\n",
            "extern fn println (s: string) -> ()\n",
            "fn main() -> int {\n",
            "  const bump = [t] (x: mut t) => { x = x }\n",
            "  println(\"ok\")\n",
            "  0\n",
            "}\n",
        ),
        "a generic lambda value",
    );
}

/// A bodied member's own generic clause no argument solves: the
/// checker's row stays empty (the routed lambda fixed nothing), so the
/// discovery plans the head-only instance over the receiver alone —
/// and the clause's variable still names itself inside the body's
/// recorded types, so the instance key refuses (DS4009), exactly the
/// shape before the clause seam. The solved shapes run in
/// `member_clause_e2e.rs`; a clause the arguments cannot infer at all
/// refuses at checking below.
#[test]
fn an_unsolved_member_clause_keeps_the_head_only_instance_refusing_at_the_instance_key() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "struct list[t]\n",
        "extern fn println (s: string) -> ()\n",
        "impl[t] list[t] {\n",
        "  fn side[r] (self, f: fn(r) -> int) -> int {\n",
        "    0\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  const n = [1, 2].side((x) => 0)\n",
        "  println(\"n=${n}\")\n",
        "  0\n",
        "}\n",
    );
    refuses_with(source, "an instance key");
}

/// A member clause the call's arguments cannot infer: the site refuses
/// at checking with the same inference failure a free generic call's
/// unsolved clause takes (DS2002), never reaching a lowering.
#[test]
fn a_member_clause_the_arguments_cannot_infer_refuses_at_the_call() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "struct list[t]\n",
        "extern fn println (s: string) -> ()\n",
        "impl[t] list[t] {\n",
        "  fn applyish[r] (self, f: fn(r) -> r) -> r {\n",
        "    f(f)\n",
        "  }\n",
        "}\n",
        "fn main() -> int {\n",
        "  const n = [1, 2].applyish((x) => x)\n",
        "  println(\"n=${n}\")\n",
        "  0\n",
        "}\n",
    );
    let mut files = Files::new();
    let id = files.add_source("infer.ds", source);
    let asts = [parse(&files, id).expect("the probe parses")];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed
            .checked
            .diags
            .iter()
            .any(|diag| human(diag, &files).contains("cannot infer `r` from this call")),
        "the unsolvable clause refuses at the call: {}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
}

/// A monomorphic impl's member with its own clause stays the plain
/// declared body: the per-shape registration covers generic impls alone,
/// so the clause-typed parameter carries a type variable at the word
/// shape and refuses there. A generic impl's member clause lowers in
/// `member_clause_e2e.rs`.
#[test]
fn a_monomorphic_impls_generic_member_refuses_at_the_parameter_word() {
    let source = concat!(
        "tag int\n",
        "tag string\n",
        "extern fn println (s: string) -> ()\n",
        "trait shown {\n",
        "  fn text(self) -> string\n",
        "}\n",
        "impl shown for int {\n",
        "  fn text(self) -> string { \"n\" }\n",
        "}\n",
        "struct carrier {\n",
        "}\n",
        "impl carrier {\n",
        "  fn pick[u: shown] (self, x: u) -> string { x.text() }\n",
        "}\n",
        "fn main() -> int {\n",
        "  println(carrier {}.pick(7))\n",
        "  0\n",
        "}\n",
    );
    refuses_with(source, "a member parameter over the impl's type variable");
}
