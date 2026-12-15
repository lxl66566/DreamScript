//! The covered-union dispatch slices end to end over the real ambient:
//! a derived show called on a receiver typed the whole enum union
//! stages the covering group's representative branch instance word and
//! the one synthesized body renders each live member; a derived show
//! over a recursive enum (the head's set is the union of its case
//! atoms) checks clean and renders whole — the container part's bound proves
//! through the covering group the same aggregation the dispatch path serves,
//! and the copy's element dispatch re-seats statically into the derived
//! body's per-shape serving; a derived `to_json` over a self-list runs whole (the codec
//! walkers stage the element dispatches themselves); a member genuinely
//! lacking the bound still refuses DS2013 at its own payload span; and
//! a `t | none` part whose members' impls come from distinct written
//! heads dispatches member-keyed at runtime when the element tier rides
//! a container body (the union's span one Tag word) or when a direct
//! call site stages the table itself, while a wider union receiver keeps
//! the belt floor at either seat and a one-head union keeps the
//! representative body.

use ds_diag::{Files, human};
use ds_lower::lower;
use ds_meta::analyze;
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_stdlib::{AMBIENT_FILE, AMBIENT_SOURCE};
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

/// Parse -> check -> lower -> round-trip -> run over the composed
/// ambient, answering the captured stdout of `main`. Panics with the
/// checker's renderings when the source does not check clean, and with
/// the lowering error when it does not lower.
fn runs(name: &str, probe: &str) -> String {
    let mut files = Files::new();
    let amb = files.add_source(AMBIENT_FILE, AMBIENT_SOURCE);
    let id = files.add_source("probe.ds", probe);
    let asts = [
        parse(&files, amb).expect("the ambient parses"),
        parse(&files, id).expect("the probe parses"),
    ];
    let analyzed = analyze(&files, &asts);
    assert!(
        analyzed.checked.diags.is_empty(),
        "{}",
        analyzed
            .checked
            .diags
            .iter()
            .map(|diag| human(diag, &files))
            .collect::<String>()
    );
    let lowered = lower(
        name,
        Hash128::compute(probe.as_bytes()),
        &analyzed.asts,
        &analyzed,
    )
    .unwrap_or_else(|err| panic!("the probe lowers: {err}"));
    let bytes = write(lowered.module());
    let module = read(&bytes).expect("the module round-trips");
    let mut registry = ModuleRegistry::new();
    registry.install_native(native::BUILTIN_MODULE, native::builtin_module());
    registry.install_platform(Platform::std());
    loader::install(&mut registry, module).expect("the module installs");
    let mut vm = Vm::new(registry);
    vm.capture_output();
    assert_eq!(
        vm.run(name, "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "the unit entry result"
    );
    String::from_utf8_lossy(vm.captured_output()).into_owned()
}

/// Parse -> check over the composed ambient: the checker's own
/// diagnostics, rendered. The lower never runs.
fn check_diags(probe: &str, files: &mut Files) -> Vec<String> {
    let amb = files.add_source(AMBIENT_FILE, AMBIENT_SOURCE);
    let id = files.add_source("probe.ds", probe);
    let asts = [
        parse(files, amb).expect("the ambient parses"),
        parse(files, id).expect("the probe parses"),
    ];
    let analyzed = analyze(files, &asts);
    analyzed
        .checked
        .diags
        .iter()
        .map(|diag| format!("{}: {}", diag.code.as_str(), human(diag, files)))
        .collect()
}

/// Parse -> check -> lower over the composed ambient, asserting the
/// lowering refuses and answering the rendered error.
fn refuses_at_lower(name: &str, probe: &str) -> String {
    let mut files = Files::new();
    let amb = files.add_source(AMBIENT_FILE, AMBIENT_SOURCE);
    let id = files.add_source("probe.ds", probe);
    let asts = [
        parse(&files, amb).expect("the ambient parses"),
        parse(&files, id).expect("the probe parses"),
    ];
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
    match lower(
        name,
        Hash128::compute(probe.as_bytes()),
        &analyzed.asts,
        &analyzed,
    ) {
        Err(err) => err.to_string(),
        Ok(_) => panic!("the probe refuses at the lowering tier"),
    }
}

/// The covered dispatch: a receiver typed the whole enum union resolves
/// through the covering group's representative branch, and the one
/// synthesized body renders whichever member the value carries.
#[test]
fn covered_union_dispatch_renders_per_member() {
    let probe = concat!(
        "#[derive(show)]\n",
        "enum lit { an_int(int), a_str(string) }\n",
        "\n",
        "fn render(v: lit) -> string {\n",
        "  v.show()\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  println(render(an_int(3)))\n",
        "  println(render(a_str(\"hi\")))\n",
        "  0\n",
        "}\n",
    );
    assert_eq!(
        runs("covered_union_dispatch", probe),
        "an_int(3)\na_str(\"hi\")\n",
        "the covered dispatch answers each member's own rendering"
    );
}

/// A derived show over a recursive enum runs whole: the container face's
/// element dispatch re-seats statically inside the per-instance copy
/// (the gate stood down for the substitutions the site concretizes),
/// so the two-word case union renders through the derived body.
#[test]
fn recursive_derive_runs_through_the_re_seated_element() {
    let probe = concat!(
        "#[derive(show)]\n",
        "enum shape { circle(float), group(list[shape]) }\n",
        "\n",
        "fn main() -> int {\n",
        "  const g = group([circle(1.0)])\n",
        "  print(g.show())\n",
        "  0\n",
        "}\n",
    );
    assert_eq!(
        runs("recursive_derive_re_seated", probe),
        "group([circle(1.0)])",
        "the recursive render answers through the re-seated element dispatch"
    );
}

/// A derived `to_json` over a self-list runs whole: the codec walkers
/// stage each element's dispatch themselves, so the recursion never
/// crosses the generic container body's one-word element tier.
#[test]
fn derived_to_json_recurses_through_a_self_list() {
    let probe = concat!(
        "#[derive(to_json)]\n",
        "enum shape { circle(float), group(list[shape]) }\n",
        "\n",
        "fn main() -> int {\n",
        "  const g = group([circle(1.0)])\n",
        "  print(shape.to_json(g).to_json())\n",
        "  0\n",
        "}\n",
    );
    assert_eq!(
        runs("derived_to_json_recursion", probe),
        "{\"group\":[[{\"circle\":[1.0]}]]}",
        "the recursive codec walk renders the nested document"
    );
}

/// A member genuinely lacking the bound still refuses at its own
/// payload span: no covering group exists, and the derive's part
/// dispatch reports the missing instance over the part's written
/// extent.
#[test]
fn derived_part_without_the_bound_still_refuses_at_check() {
    let probe = concat!(
        "struct bare { x: int }\n",
        "\n",
        "#[derive(show)]\n",
        "enum holder { wrap(bare) }\n",
        "\n",
        "fn main() -> int {\n",
        "  0\n",
        "}\n",
    );
    let mut files = Files::new();
    let diags = check_diags(probe, &mut files);
    assert!(
        diags
            .iter()
            .any(|diag| diag.starts_with("DS2013") && diag.contains("no instance of `show`")),
        "the member lacking show refuses DS2013: {diags:?}"
    );
}

/// A `t | none` part whose members' impls come from distinct written
/// heads answers member-wise, so the derive's own part call — a direct
/// site over the `int | none` union — stages the member-keyed table and
/// refuses at the show dispatch's keyed-union gate: the union spans the
/// tag word plus the payload word, more than the one staged word.
#[test]
fn optional_part_of_distinct_heads_refuses_at_the_check_gate() {
    let probe = concat!(
        "#[derive(show)]\n",
        "struct holder { v: int | none }\n",
        "\n",
        "fn main() -> int {\n",
        "  0\n",
        "}\n",
    );
    let mut files = Files::new();
    let diags = check_diags(probe, &mut files);
    assert_eq!(
        diags.len(),
        1,
        "the gate carries the one refusal: {diags:?}"
    );
    assert!(
        diags[0].starts_with("DS2001: error[DS2001]: `show` over the union refuses")
            && diags[0].contains("`none | int` spans a tag word beside its payload"),
        "the keyed-union gate names the receiver's span: {diags:?}"
    );
}

/// The member-keyed dispatch end to end over the real ambient: a
/// `color | flavor` element (every member payload-free, the union's
/// span one Tag word) through the list show face renders whichever
/// member each element carries — the staged evidence word is the
/// per-member chain table, the VM dispatch reads the receiver's live
/// tag and picks the serving body.
#[test]
fn optional_union_element_renders_per_member_through_the_container() {
    let probe = concat!(
        "#[derive(show)]\n",
        "enum color { red, green }\n",
        "#[derive(show)]\n",
        "enum flavor { sour, sweet }\n",
        "\n",
        "fn main() -> int {\n",
        "  const xs: list[color | flavor] = [color::red, flavor::sour]\n",
        "  println(xs.show())\n",
        "  0\n",
        "}\n",
    );
    assert_eq!(
        runs("optional_union_element", probe),
        "[red, sour]\n",
        "the member-keyed dispatch answers each element's own rendering"
    );
}

/// The direct seat: a static call site over a concrete union receiver
/// stages the keyed table itself and lowers through a live-tag dispatch
/// instead of a one-callee slot — the same mechanism the container seats
/// bake. The tail site (`render`) rides the frame-reuse transfer and the
/// value site (`bind`) the plain CALLG staging.
#[test]
fn direct_union_receiver_renders_per_member() {
    let probe = concat!(
        "#[derive(show)]\n",
        "enum colour { red, green }\n",
        "#[derive(show)]\n",
        "enum flavour { sour, sweet }\n",
        "\n",
        "fn render(v: colour | flavour) -> string { v.show() }\n",
        "\n",
        "fn bind(v: colour | flavour) -> string {\n",
        "  const s = v.show()\n",
        "  s\n",
        "}\n",
        "\n",
        "fn main() -> int {\n",
        "  println(render(colour::red))\n",
        "  println(render(flavour::sweet))\n",
        "  println(bind(flavour::sour))\n",
        "  println(bind(colour::green))\n",
        "  0\n",
        "}\n",
    );
    assert_eq!(
        runs("direct_union_receiver", probe),
        "red\nsweet\nsour\ngreen\n",
        "the direct seat picks each member's own rendering"
    );
}

/// A one-head union receiver at a direct site keeps the existing
/// per-branch staging: `flag`'s derived head covers both members, so the
/// recorded representative names the one body and no table bakes.
#[test]
fn direct_one_head_union_receiver_rides_the_one_body() {
    let probe = concat!(
        "#[derive(show)]\n",
        "enum flag { on, off }\n",
        "\n",
        "fn render(f: flag) -> string { f.show() }\n",
        "\n",
        "fn main() -> int {\n",
        "  println(render(flag::on))\n",
        "  println(render(flag::off))\n",
        "  0\n",
        "}\n",
    );
    assert_eq!(
        runs("direct_one_head_receiver", probe),
        "on\noff\n",
        "the one-head cover keeps the representative body"
    );
}

/// The same member-keyed word through a free generic bound's entering
/// site: the staged table rides the frame's evidence slot into the
/// demanded container body and the sentinel dispatch reads it — both
/// seats share the one mechanism.
#[test]
fn free_generic_bound_stages_the_member_table() {
    let probe = concat!(
        "#[derive(show)]\n",
        "enum color { red, green }\n",
        "#[derive(show)]\n",
        "enum flavor { sour, sweet }\n",
        "\n",
        "fn enter[t: show] (xs: list[t]) -> string { xs.show() }\n",
        "\n",
        "fn main() -> int {\n",
        "  const xs: list[color | flavor] = [color::red, flavor::sour]\n",
        "  println(enter(xs))\n",
        "  0\n",
        "}\n",
    );
    assert_eq!(
        runs("free_generic_member_table", probe),
        "[red, sour]\n",
        "the free generic's bound stages the table the sentinel reads"
    );
}

/// A one-head payload-free union rides the existing per-branch staging
/// unchanged: the covering group's representative branch bakes the one
/// derived body, which matches the live member itself — the evidence
/// word stays the ordinary constant, no member-keyed table needed.
#[test]
fn payloadfree_union_list_renders_through_the_one_head() {
    let probe = concat!(
        "#[derive(show)]\n",
        "enum flag { on, off }\n",
        "\n",
        "fn main() -> int {\n",
        "  const xs: list[flag] = [flag::on, flag::off]\n",
        "  println(xs.show())\n",
        "  0\n",
        "}\n",
    );
    assert_eq!(
        runs("payloadfree_union_list", probe),
        "[on, off]\n",
        "the one-head cover renders each member through the one body"
    );
}

/// A wider union element renders through the keyed serving tier: the
/// element's member-keyed cover dispatches on the live tag at the keyed
/// tier, each covered member's serving copy claiming the staged span
/// whole (`int | none` spans the tag word plus the payload word) and
/// reading the member's words through the union layout's own offsets.
#[test]
fn wider_union_element_renders_through_the_keyed_copies() {
    let probe = concat!(
        "fn main() -> int {\n",
        "  const xs: list[int | none] = [1, none]\n",
        "  println(xs.show())\n",
        "  0\n",
        "}\n",
    );
    assert_eq!(
        runs("wider_union_keyed_copies", probe),
        "[1, none]\n",
        "the keyed serving copies answer each member's own rendering"
    );
}

/// Two applications of one trait over one written union head are two impl
/// items: the union receiver's two covering groups stay ambiguity, and
/// the call's own document argument decides the face — each call reaches
/// its own row set's body.
#[test]
fn union_head_two_faces_dispatch_by_the_argument() {
    let probe = concat!(
        "enum left { l }\n",
        "enum right { r }\n",
        "enum heavy { h }\n",
        "enum light { w }\n",
        "trait paint[d] {\n",
        "  fn paint(self, doc: d) -> string\n",
        "}\n",
        "impl paint[heavy] for left | right {\n",
        "  fn paint(self, doc: heavy) -> string { \"heavy\" }\n",
        "}\n",
        "impl paint[light] for left | right {\n",
        "  fn paint(self, doc: light) -> string { \"light\" }\n",
        "}\n",
        "fn run(u: left | right, h: heavy, w: light) -> () {\n",
        "  println(u.paint(h))\n",
        "  println(u.paint(w))\n",
        "  ()\n",
        "}\n",
        "fn main() -> int {\n",
        "  run(left::l, heavy::h, light::w)\n",
        "  0\n",
        "}\n",
    );
    assert_eq!(
        runs("union_head_two_faces", probe),
        "heavy\nlight\n",
        "each call dispatches the impl item its own argument names"
    );
}

/// A value every covering row holds rides the one staged argument set:
/// both rows spell the parameter `docj`, so the site's re-span and slide
/// match whichever member the value carries and the call runs.
#[test]
fn a_member_keyed_cover_runs_a_shared_argument() {
    let probe = concat!(
        "struct docj { n: int }\n",
        "tag left\n",
        "tag right\n",
        "trait enc2[d] {\n",
        "  fn encode(self, doc: d) -> d\n",
        "}\n",
        "impl enc2[docj] for left {\n",
        "  fn encode(self, doc: docj) -> docj { docj { n: doc.n } }\n",
        "}\n",
        "impl enc2[docj] for right {\n",
        "  fn encode(self, doc: docj) -> docj { docj { n: doc.n + 1 } }\n",
        "}\n",
        "fn calls(u: left | right) -> docj {\n",
        "  u.encode(docj { n: 3 })\n",
        "}\n",
        "fn main() -> int {\n",
        "  println(str(calls(right).n))\n",
        "  0\n",
        "}\n",
    );
    assert_eq!(
        runs("shared_argument", probe),
        "4\n",
        "the serving row's body takes the one staged argument"
    );
}

/// One static argument set cannot satisfy two rows that stage the
/// parameter into different words, so the lowering refuses instead of
/// sliding the wrong span into the live member's body.
#[test]
fn a_member_keyed_cover_refuses_disagreeing_staged_words() {
    let probe = concat!(
        "tag left\n",
        "tag right\n",
        "trait enc2[d] {\n",
        "  fn encode(self, doc: d) -> d\n",
        "}\n",
        "impl enc2[int] for left {\n",
        "  fn encode(self, doc: int) -> int { doc }\n",
        "}\n",
        "impl enc2[int | none] for right {\n",
        "  fn encode(self, doc: int | none) -> int | none { doc }\n",
        "}\n",
        "fn calls(u: left | right) -> int {\n",
        "  u.encode(3)\n",
        "}\n",
        "fn main() -> int {\n",
        "  println(str(calls(left)))\n",
        "  0\n",
        "}\n",
    );
    let err = refuses_at_lower("disagreeing_argument", probe);
    assert!(
        err.contains("outside the M3 runtime contract")
            && err.contains("a member-keyed dispatch's argument")
            && err.contains("the rows disagree"),
        "the refusal names the disagreement: {err}"
    );
}

/// The container show face renders substituted elements spanning more
/// than one word: the list and map show bodies dispatch their element
/// over the copy's own bound variable (an assumption seat the checker's
/// records name no dispatch for), the discovery anticipates it, plans
/// the serving tuple show member's per-shape body, and the copy's
/// re-seated dispatch enters it at the whole staged span. The
/// a2-demanded-one-body-union card's measured container face.
#[test]
fn the_container_show_face_renders_wide_element_values() {
    let probe = concat!(
        "fn main() -> int {\n",
        "  var part = map[string,(int,int)]()\n",
        "  const _ = part.set(\"a\", (1,2))\n",
        "  println(part.show())\n",
        "  const xs: list[(int,string)] = [(1,\"a\")]\n",
        "  println(xs.show())\n",
        "  0\n",
        "}\n",
    );
    assert_eq!(
        runs("container_wide_elements", probe),
        "{\"a\": (1, 2)}\n[(1, \"a\")]\n",
        "the container show face answers elements spanning two words"
    );
}

/// The keyed serving tier's consuming face: a deinit-carrying member
/// consumed through the keyed dispatch re-anchors the claim under the
/// serving copy's own band and fires exactly once (at the copy's
/// death), the payload-free member fires nothing, and the container
/// death over the surviving elements fires each remaining hook once.
/// The dispatch rides a generic body's own bound (the carrier the
/// checker's wide gate stands down on), the union riding the variable
/// the same way the container faces do.
#[test]
fn a_consuming_keyed_member_fires_its_claim_exactly_once() {
    let probe = concat!(
        "struct held: ~Copyable {\n",
        "  n: int\n",
        "  deinit { println(\"dropped ${str(self.n)}\") }\n",
        "}\n",
        "tag gone\n",
        "trait eat {\n",
        "  fn eat(move self) -> ()\n",
        "}\n",
        "impl eat for held {\n",
        "  fn eat(move self) -> () { println(\"ate ${str(self.n)}\") }\n",
        "}\n",
        "impl eat for gone {\n",
        "  fn eat(move self) -> () { println(\"nothing\") }\n",
        "}\n",
        "fn take[t: eat](move v: t) -> () {\n",
        "  v.eat()\n",
        "}\n",
        "fn main() -> int {\n",
        "  take(held { n: 3 })\n",
        "  take(gone)\n",
        "  const keep: list[held | gone] = [gone, held { n: 9 }]\n",
        "  println(\"scope ends\")\n",
        "  0\n",
        "}\n",
    );
    assert_eq!(
        runs("consuming_keyed_member", probe),
        "ate 3\ndropped 3\nnothing\nscope ends\ndropped 9\n",
        "the consuming keyed member fires its claim once, the container death once"
    );
}

/// The boundary face beside the keyed serving tier: a
/// two-application-head union through a generic carrier keeps the
/// belt's own honest refusal at the copy's re-seat — the seat's bound
/// face lives in the checker's per-site records, and the live resolve
/// stays face-blind (two applications of one trait over one written
/// union head answer no unique serving instance per member). Lifting
/// the face into the re-seat is the follower's scope, never this
/// slice's.
#[test]
fn a_wide_two_application_head_union_keeps_the_belt_refusal() {
    let probe = concat!(
        "struct left { n: int }\n",
        "struct right { n: int }\n",
        "struct heavy { n: int }\n",
        "struct light { n: int }\n",
        "trait paint[d] {\n",
        "  fn paint(self, doc: d) -> string\n",
        "}\n",
        "impl paint[heavy] for left | right {\n",
        "  fn paint(self, doc: heavy) -> string { \"heavy\" }\n",
        "}\n",
        "impl paint[light] for left | right {\n",
        "  fn paint(self, doc: light) -> string { \"light\" }\n",
        "}\n",
        "fn face_heavy[t: paint[heavy]](move u: t) -> () {\n",
        "  println(u.paint(heavy { n: 1 }))\n",
        "}\n",
        "fn main() -> int {\n",
        "  face_heavy(left { n: 1 })\n",
        "  0\n",
        "}\n",
    );
    let err = refuses_at_lower("wide_two_face_union", probe);
    assert!(
        err.contains("a bound dispatch over the copy's substituted element")
            && err.contains("no unique serving instance"),
        "the belt refusal names the face-blind seat: {err}"
    );
}

/// An application-atom member renders through its own tag id at the
/// keyed serving tier: `list[int] | list[string]` spans the tag word
/// beside the element handle, the covering instances are the generic
/// list-show body's per-shape servings, and the keyed dispatch picks
/// each application's own rendering.
#[test]
fn an_application_atom_member_renders_through_its_own_tag_id() {
    let probe = concat!(
        "fn main() -> int {\n",
        "  const xs: list[list[int] | list[string]] = [[1, 2], [\"a\"]]\n",
        "  println(xs.show())\n",
        "  0\n",
        "}\n",
    );
    assert_eq!(
        runs("application_atom_keyed", probe),
        "[[1, 2], [\"a\"]]\n",
        "the keyed dispatch answers each application's own rendering"
    );
}

/// The derived record's map part renders over wide values: the derive's
/// own body enters the map show body at a concrete site (its part
/// dispatch records at the part's written extent), and the copy's
/// element seat anticipates the tuple show body the same way.
#[test]
fn a_derived_records_map_part_renders_over_wide_values() {
    let probe = concat!(
        "#[derive(show)]\n",
        "struct rec { part: map[string,(int,int)] }\n",
        "fn main() -> int {\n",
        "  var part = map[string,(int,int)]()\n",
        "  const _ = part.set(\"a\", (1,2))\n",
        "  const r = rec { part: part }\n",
        "  println(r.show())\n",
        "  0\n",
        "}\n",
    );
    assert_eq!(
        runs("derived_map_part_wide", probe),
        "rec { part: {\"a\": (1, 2)} }\n",
        "the derived record's map part answers the wide values"
    );
}
