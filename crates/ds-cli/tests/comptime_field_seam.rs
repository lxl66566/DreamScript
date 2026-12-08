//! End-to-end through the `ds` binary over the real ambient: the
//! comptime field seam — `for comptime f in fields(t)` unrolls over a
//! written struct's fields at check time, the record binder's `name`
//! and `tag` members string constants each copy and the keyed access
//! `x.[f.name]` a fixed field offset the copy resolves — run once
//! through the cold path's served artifacts and once bypassing every
//! cache (`--no-cache`), so the splice and the fresh lowering agree.
//! The walker rows pin `fields(t)` over the fn's own generic parameter:
//! the once-check marks the loop and each concrete entering site's
//! expansion walk unrolls it under its own shape, the per-copy records
//! keyed by the walked fn's definition and solved arguments — the
//! per-shape sums, the composed generic caller sharing one instance,
//! the name and tag rows, a written loop nested inside a per-instance
//! copy, and per-instance loops nested in each other. The refusal pins
//! hold the seam's doors: a written struct alone walks (an enum's
//! cases and a generic head refuse, an instance over a non-struct
//! shape refusing at its expansion), the record binder is no runtime
//! value and projects only its `name` and `tag` members (its `type`
//! member a comptime fact), the keyed access keys only a record's
//! name, member and generic dispatch inside a copy lowers from the
//! copy's own records (the plan-side demand and discovery walks read
//! them) while a lambda, a spawn child, and a nursery inside a copy
//! lower from the mint site's copy path (the synthesized body's
//! records descend it), a per-instance loop over a generic impl
//! member's own variable unrolls under each concrete entering shape
//! (the member's ONE Raw-word body, a variable written receiver's,
//! refuses), and the loop lives only in runtime code over a resolvable
//! projection
//! (a comptime fn and a non-`fields` iterable refuse). The nested rows
//! pin the copy record's `type` member: `fields(f.type)` projects the
//! enclosing copy's own field type at check time, unrolling one nested
//! copy per field of that struct type, the nested record's
//! `name`/`tag`/`type` members composing recursively; a field whose
//! type is no written struct
//! refuses, and `f.type` outside the projection argument refuses (no
//! runtime value, no binding, no field read).

use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Output},
};

mod support;

fn workdir(name: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-comptime-field-{name}-"))
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Runs the command, removes the working directory, answers the
/// process output.
fn run(command: &mut Command, dir: &PathBuf) -> Output {
    let out = command.output().expect("the binary runs");
    let _ = fs::remove_dir_all(dir);
    out
}

/// One row per line: the keyed reads' sum (3+4+5), the keyed writes'
/// all-nines readback, the name constants concatenated in field order,
/// the nested loops' 3x3 count, the generic fn's two instances each
/// counting its own three copies, and the `name`-keyed struct's fields
/// read by their own constants (the text row, the width row). The
/// walker rows: the per-instance sums over both shapes (1+2+3, 7+8),
/// the composed caller's shared instance (3*2), one shape's name and
/// tag rows, the written loop nested inside a per-instance copy (3
/// fields x the pair's sum 3), and the per-instance loops nested in
/// each other (2 copies x the pair's sum 3). The dispatch rows pin the
/// dispatch inside a copy: the copy-local generic call plans its
/// instance at the copy site (3+4), the concrete trait call stages per
/// copy (`tt`), the bound-receiver trait call rides the frame's
/// runtime evidence slot (`t,t,`), the inherent member call lowers its
/// native seam (4+4), the interpolation hole's implicit show answers
/// inside the copy (v=5, v=6), and the per-instance copies carry their
/// own dispatch (2+3, and the field count 2). The trailing `0` is the
/// run's own answer line, as every golden pins. The nested rows: the
/// keyed sum through both offsets (1+2+3+4), the chained name
/// constants, the nested records' tags, the three-level projection's
/// count (2x2x1) and its keyed sum (1+2+3+4), the per-instance
/// enclosing loop projecting its own nested field set per shape (4,
/// then 6), the nested copies reading the enclosing copy's own local
/// counters (l=2, r=2, and the per-instance keyed sum 10), and a
/// generic application's written fields ranging under
/// its own solved signature (the per-instance `slot[int]` loop 3, the
/// written `slot[int]` field sums 4+5, and the substituted nested
/// projection 2). The callable rows: a written copy's capturing lambda
/// prints its own copy's keyed read (l=1, l=hi — the capture's type is
/// the copy's), a written copy's block fn answers per copy (4, l, 4,
/// r), the per-instance lambda bodies sum their shape (3+4,
/// 3+4+5), the copy's spawned child reads its projected record with the
/// enclosing nursery joining the answers (1+2), and each copy's own
/// nursery joins its two children (2*5, 2*6).
const GOLDEN: &str = concat!(
    "12\n",
    "27\n",
    "abc\n",
    "9\n",
    "6\n",
    "6\n",
    "nu\n",
    "2\n",
    "6\n",
    "15\n",
    "6\n",
    "a,b,\n",
    "a=int b=int c=int \n",
    "9\n",
    "6\n",
    "6\n",
    "7\n",
    "tt\n",
    "t,t,\n",
    "8\n",
    "v=5\n",
    "v=6\n",
    "5\n",
    "2\n",
    "10\n",
    "l.a l.b r.a r.b \n",
    "a=int b=int a=int b=int \n",
    "4\n",
    "10\n",
    "4\n",
    "6\n",
    "3\n",
    "9\n",
    "2\n",
    "l=1\n",
    "l=hi\n",
    "4\n",
    "l\n",
    "4\n",
    "r\n",
    "7\n",
    "12\n",
    "3\n",
    "10\n",
    "12\n",
    "l=2\n",
    "r=2\n",
    "10\n",
    "",
);

#[test]
fn the_comptime_field_seam_answers_through_the_served_ambient() {
    let dir = workdir("served");
    let out = run(
        Command::new(env!("CARGO_BIN_EXE_ds"))
            .arg("run")
            .arg(fixture("comptime_field_seam.ds"))
            .env("DS_CACHE", dir.join("cache")),
        &dir,
    );
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), GOLDEN);
}

/// The same seam bypassing every cache: the fresh lowering must agree
/// with the served splice byte for byte.
#[test]
fn the_comptime_field_seam_agrees_fresh() {
    let dir = workdir("fresh");
    let out = run(
        Command::new(env!("CARGO_BIN_EXE_ds"))
            .arg("run")
            .arg("--no-cache")
            .arg(fixture("comptime_field_seam.ds"))
            .env("DS_CACHE", dir.join("cache")),
        &dir,
    );
    assert!(out.status.success(), "the run failed: {out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), GOLDEN);
}

/// One refusal pin: the fixture source and the diagnostic fragment its
/// one refusal must carry.
const PINS: &[(&str, &str)] = &[
    (
        "struct pair { l: int, r: int }
enum turn { left, right }

fn main() -> () {
  for comptime f in fields(turn) {
    println(f.name)
  }
}
",
        "an enum's cases carry no field offsets",
    ),
    (
        "struct slot[t] { item: t }

fn main() -> () {
  for comptime f in fields(slot) {
    println(f.name)
  }
}
",
        "a generic head's fields are per-application facts",
    ),
    (
        "struct pair { l: int, r: int }

fn main() -> () {
  for comptime f in fields(pair) {
    println(f)
  }
}
",
        "the comptime record is no runtime value",
    ),
    (
        "struct pair { l: int, r: int }

fn main() -> () {
  var p = pair { l: 1, r: 2 }
  for comptime f in fields(pair) {
    p.[f] = 1
  }
  println(p.l.show())
}
",
        "not a comptime field name",
    ),
    (
        "struct pair { l: int, r: int }

fn main() -> () {
  for comptime f in fields(pair) {
    println(f.type)
  }
}
",
        "its `type` member only spells the nested `fields(f.type)` loop's iterable",
    ),
    (
        "struct inner { a: int }
struct outer { l: inner }

fn main() -> () {
  for comptime f in fields(outer) {
    const g = f.type
    println(g)
  }
}
",
        "its `type` member only spells the nested `fields(f.type)` loop's iterable",
    ),
    (
        "struct inner { a: int }
struct mixed { l: inner, name: string }

fn main() -> () {
  for comptime f in fields(mixed) {
    for comptime g in fields(f.type) {
      println(g.name)
    }
  }
}
",
        "this field's type is `string`",
    ),
    (
        "struct inner { a: int }
struct outer { l: inner }

fn main() -> () {
  const p = outer { l: inner { a: 1 } }
  for comptime f in fields(outer) {
    for comptime g in fields(p.type) {
      println(g.name)
    }
  }
}
",
        "projects an enclosing `for comptime` record's `type` member",
    ),
    (
        "enum turn { left, right }

struct pair { l: int, r: int }

fn per_sum[t] (p: t) -> int {
  var total = 0
  for comptime f in fields(t) {
    total += p.[f.name]
  }
  total
}

fn main() -> () {
  println(per_sum(left).show())
}
",
        "an enum's cases, a builtin",
    ),
    (
        "struct pair { l: int, r: int }

fn walk[t] (x: t) -> int {
  for comptime f in fields(t) {
    println(f.name)
  }
  1
}

fn main() -> () {
  println(\"0\")
}
",
        "",
    ),
    (
        "struct pair { l: int, r: int }

fn main() -> () {
  var total = 0
  for comptime f in total {
    total += 1
  }
  println(total.show())
}
",
        "not a `fields` projection",
    ),
    // A copy-local binder's affine fact is the copy's own record: a
    // double move inside one copy refuses exactly like a body-local one.
    (
        "struct res: ~Copyable { id: int, deinit { println(\"d\") } }
struct pair { l: int, r: int }

fn main() -> () {
  for comptime f in fields(pair) {
    const a = res { id: 1 }
    const b = a
    const c = a
    println(f.name)
  }
}
",
        "is no longer usable",
    ),
    (
        "struct pair { l: int, r: int }

fn main() -> () {
  for comptime f in fields(pair) {
    var total = 0
    const add = () -> () { total += 1 }
    add()
    println(total.show())
  }
}
",
        "moved here",
    ),
    // The per-instance copy's affine facts come from the expansion's
    // own records: a double move inside one refuses exactly like the
    // written loop's above.
    (
        "struct res: ~Copyable { id: int, deinit { println(\"d\") } }
struct pair { l: int, r: int }

fn probe[t] (p: t) -> int {
  for comptime f in fields(t) {
    const a = res { id: 1 }
    const b = a
    const c = a
    println(f.name)
  }
  0
}

fn main() -> () {
  println(probe(pair { l: 1, r: 2 }).show())
}
",
        "is no longer usable",
    ),
    // A `var` bound inside a per-instance copy and captured by a lambda
    // there moves at the construction, the read after it refusing.
    (
        "struct pair { l: int, r: int }

fn probe[t] (p: t) -> int {
  for comptime f in fields(t) {
    var total = 0
    const add = () -> () { total += 1 }
    add()
    println(total.show())
  }
  0
}

fn main() -> () {
  println(probe(pair { l: 1, r: 2 }).show())
}
",
        "moved here",
    ),
    (
        "struct pair { l: int, r: int }

fn schema(comptime t: type) -> string {
  for comptime f in fields(t) {
    println(f.name)
  }
  \"\"
}
",
        "already evaluates at compile time",
    ),
    (
        "struct pair { l: int, r: int }

fn main() -> () {
  var p = pair { l: 1, r: 2 }
  for comptime f in fields(pair) {
    p.[f.name] = 1
  }
  println(p.l.show())
}
",
        "",
    ),
    // A copy-local block fn's body types under the copy's scope, so its
    // binders' facts live in the copy's record: the double move inside
    // the block fn refuses exactly like the copy body's own.
    (
        "struct res: ~Copyable { id: int, deinit { println(\"d\") } }
struct cellrow { v: int }

fn go(p: string) -> int {
  for comptime f in fields(cellrow) {
    fn eat() -> int {
      const a = res { id: 1 }
      const b = a
      const c = a
      0
    }
    eat()
  }
  0
}

fn main() -> () {
  println(go(\"q\").show())
}
",
        "is no longer usable",
    ),
    (
        "struct res: ~Copyable { id: int, deinit { println(\"d\") } }
struct cellrow { v: int }

fn probe[t](x: t) -> int {
  for comptime f in fields(t) {
    fn eat() -> int {
      const a = res { id: 1 }
      const b = a
      const c = a
      0
    }
    eat()
  }
  0
}

fn main() -> () {
  println(probe(cellrow { v: 1 }).show())
}
",
        "is no longer usable",
    ),
];

/// The member walker's passing rows: a generic impl member whose body
/// holds a per-instance loop over the impl's own variable, entered by
/// two concrete shapes — each shape's own expansion unrolls the loop
/// under its field set, so its copies' `name` constants concatenate per
/// shape.
const RUN_PASSES: &[(&str, &str)] = &[(
    "struct na { a: int, b: int }
struct ca { w: int }
trait name_rows { fn names(self) -> string }
impl name_rows for na { fn names(self) -> string { \"\" } }
impl name_rows for ca { fn names(self) -> string { \"\" } }

struct box2[t] { item: t }

impl [t: name_rows] name_rows for box2[t] {
  fn names(self) -> string {
    var out = \"\"
    for comptime f in fields(t) {
      out += f.name
    }
    out
  }
}

fn main() -> () {
  const a: box2[na] = box2 { item: na { a: 1, b: 2 } }
  const c: box2[ca] = box2 { item: ca { w: 3 } }
  println(a.names())
  println(c.names())
}
",
    "ab\nw\n",
)];

/// The run-stage refusal rows: a member body's ONE Raw-word body — the
/// shape a site still naming a variable enters, here through a free
/// generic wrapper's parameter — lowers over the impl's type variable,
/// so its per-instance loop has no shape to project. A design boundary,
/// not the member door: a concrete entering shape plans its own instance
/// body and carries the expansion scope (`RUN_PASSES`).
const RUN_PINS: &[(&str, &str)] = &[(
    "struct box2[t] { item: t }
struct pt {}
trait shows { fn show(self) -> string }
impl shows for pt { fn show(self) -> string { \"pt\" } }

impl [t: shows] shows for box2[t] {
  fn show(self) -> string {
    var total = 0
    for comptime f in fields(t) {
      total += 1
    }
    total.show()
  }
}

fn enter[t: shows] (b: box2[t]) -> string { b.show() }

fn main() -> () {
  const b: box2[pt] = box2 { item: pt {} }
  println(enter(b))
}
",
    "only a concrete entering shape projects the loop's fields",
)];

#[test]
fn the_seam_refusals_hold_their_doors_and_the_keyed_write_passes_clean() {
    let dir = workdir("pins");
    let cache = dir.join("cache");
    fs::create_dir_all(&cache).expect("the cache dir writes");
    for (index, (source, expected)) in PINS.iter().enumerate() {
        let path = dir.join(format!("pin{index}.ds"));
        fs::write(&path, source).expect("the pin fixture writes");
        let out = Command::new(env!("CARGO_BIN_EXE_ds"))
            .arg("check")
            .arg(&path)
            .env("DS_CACHE", &cache)
            .output()
            .expect("the binary runs");
        let stderr = String::from_utf8_lossy(&out.stderr);
        let errors = stderr.matches("error[").count();
        if expected.is_empty() {
            assert!(
                out.status.success(),
                "pin {index}: the clean fixture checks clean (stderr: {stderr})"
            );
            assert_eq!(errors, 0, "pin {index}: no diagnostic expected: {stderr}");
        } else {
            assert!(
                !out.status.success(),
                "pin {index}: the refusal fires (stderr: {stderr})"
            );
            assert_eq!(
                errors, 1,
                "pin {index}: one diagnostic, the copies share their spans: {stderr}"
            );
            assert!(
                stderr.contains(expected),
                "pin {index}: the refusal names its seam (stderr: {stderr})"
            );
        }
    }
    for (index, (source, expected)) in RUN_PINS.iter().enumerate() {
        let path = dir.join(format!("one-body-pin{index}.ds"));
        fs::write(&path, source).expect("the pin fixture writes");
        let out = Command::new(env!("CARGO_BIN_EXE_ds"))
            .arg("check")
            .arg(&path)
            .env("DS_CACHE", &cache)
            .output()
            .expect("the binary runs");
        assert!(
            out.status.success(),
            "run pin {index}: the door source checks clean (stderr: {})",
            String::from_utf8_lossy(&out.stderr)
        );
        let out = Command::new(env!("CARGO_BIN_EXE_ds"))
            .arg("run")
            .arg(&path)
            .env("DS_CACHE", &cache)
            .output()
            .expect("the binary runs");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "run pin {index}: the ONE body refuses (stderr: {stderr})"
        );
        assert!(
            stderr.contains(expected),
            "run pin {index}: the refusal names its seam (stderr: {stderr})"
        );
    }
    for (index, (source, expected)) in RUN_PASSES.iter().enumerate() {
        let path = dir.join(format!("run-pin{index}.ds"));
        fs::write(&path, source).expect("the pin fixture writes");
        let out = Command::new(env!("CARGO_BIN_EXE_ds"))
            .arg("run")
            .arg(&path)
            .env("DS_CACHE", &cache)
            .output()
            .expect("the binary runs");
        assert!(
            out.status.success(),
            "run pin {index}: the member walker lowers (stderr: {})",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            *expected,
            "run pin {index}: each entering shape's expansion answers its own copies"
        );
    }
    let _ = fs::remove_dir_all(dir);
}
/// The instance key hears the per-instance copy's records: two entering
/// shapes whose field atoms lower identically (one integer word each)
/// carry different `shows` impls, and the keyed read's trait dispatch
/// inside the copy stages its own shape's impl — the fold reading only
/// the body-wide tables would share one instance body and bake the
/// first shape's impl into both calls. Served and fresh agree.
#[test]
fn the_per_instance_copys_dispatch_keys_its_own_instances() {
    let source = "struct ia { w: int }\nstruct ca { w: char }\nstruct si { v: ia }\nstruct sc { \
                  v: ca }\n\ntrait shows { fn show(self) -> string }\nimpl shows for ia { fn \
                  show(self) -> string { \"i\" } }\nimpl shows for ca { fn show(self) -> string { \
                  \"c\" } }\n\nfn probe[t](p: t) -> string {\n  var out = \"\"\n  for comptime f \
                  in fields(t) {\n    out += p.[f.name].show()\n  }\n  out\n}\n\nfn main() -> () \
                  {\n  println(probe(si { v: ia { w: 1 } }))\n  println(probe(sc { v: ca { w: 'z' \
                  } }))\n}\n";
    for mode in ["", "--no-cache"] {
        let dir = workdir("dispatch-key");
        let path = dir.join("dispatch_key.ds");
        fs::write(&path, source).expect("the fixture writes");
        let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
        command
            .arg("run")
            .arg(&path)
            .env("DS_CACHE", dir.join("cache"));
        if !mode.is_empty() {
            command.arg(mode);
        }
        let out = run(&mut command, &dir);
        assert!(
            out.status.success(),
            "the dispatch-key run passes ({mode}): {out:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "i\nc\n",
            "each shape stages its own impl ({mode})"
        );
    }
}

/// The generic callee a body stages keys its own planned body: two
/// entering shapes whose solved arguments take the same shape (one
/// integer word each) hand same-shaped but impl-distinct records to a
/// generic callee whose own per-instance copy dispatches on them —
/// inner[ta] and inner[tc] plan distinct bodies, and the caller's fold
/// riding the callee's transitive key alone stages each shape's own
/// callee. The copy-local site and the variable-argument site (its
/// instances expanded by the concrete entering calls beside it) both
/// pin; served and fresh agree.
#[test]
fn the_generic_callees_transitive_key_keys_the_staged_callee_bodies() {
    let copy_local =
        "struct ia { w: int }\nstruct ca { w: char }\ntrait shows { fn show(self) -> string \
         }\nimpl shows for ia { fn show(self) -> string { \"i\" } }\nimpl shows for ca { fn \
         show(self) -> string { \"c\" } }\nstruct ta { v: ia }\nstruct tc { v: ca }\nstruct sa { \
         v: ta }\nstruct sd { v: tc }\n\nfn inner[t](x: t) -> string {\n  var out = \"\"\n  for \
         comptime f in fields(t) {\n    out += x.[f.name].show()\n  }\n  out\n}\n\nfn probe[t](p: \
         t) -> string {\n  var out = \"\"\n  for comptime f in fields(t) {\n    out += \
         inner(p.[f.name])\n  }\n  out\n}\n\nfn main() -> () {\n  println(probe(sa { v: ta { v: \
         ia { w: 1 } } }))\n  println(probe(sd { v: tc { v: ca { w: 'z' } } }))\n}\n";
    let body_wide = "struct ia { w: int }\nstruct ca { w: char }\ntrait shows { fn show(self) -> \
                     string }\nimpl shows for ia { fn show(self) -> string { \"i\" } }\nimpl \
                     shows for ca { fn show(self) -> string { \"c\" } }\nstruct ta { v: ia \
                     }\nstruct tc { v: ca }\n\nfn inner[t](x: t) -> string {\n  var out = \"\"\n  \
                     for comptime f in fields(t) {\n    out += x.[f.name].show()\n  }\n  \
                     out\n}\n\nfn probe[t](p: t) -> string {\n  inner(p)\n}\n\nfn main() -> () \
                     {\n  println(inner(ta { v: ia { w: 1 } }))\n  println(inner(tc { v: ca { w: \
                     'z' } }))\n  println(probe(ta { v: ia { w: 2 } }))\n  println(probe(tc { v: \
                     ca { w: 'y' } }))\n}\n";
    let cases = [
        (
            copy_local,
            "i\nc\n",
            "the copy-local site stages its own callee",
        ),
        (
            body_wide,
            "i\nc\ni\nc\n",
            "the variable-argument site stages its own callee",
        ),
    ];
    for (index, (source, golden, note)) in cases.into_iter().enumerate() {
        for mode in ["", "--no-cache"] {
            let dir = workdir("callee-key");
            let path = dir.join(format!("callee_key{index}.ds"));
            fs::write(&path, source).expect("the fixture writes");
            let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
            command
                .arg("run")
                .arg(&path)
                .env("DS_CACHE", dir.join("cache"));
            if !mode.is_empty() {
                command.arg(mode);
            }
            let out = run(&mut command, &dir);
            assert!(
                out.status.success(),
                "the callee-key run passes ({note}, {mode}): {out:?}"
            );
            assert_eq!(
                String::from_utf8_lossy(&out.stdout),
                golden,
                "each shape stages its own callee ({note}, {mode})"
            );
        }
    }
}

/// The loop-free caller composes: `wrap` holds the per-instance loop and
/// `outer` holds only its calls, so `outer`'s own transit walk re-records
/// the nested sites under each entering shape and the fresh-site diff
/// queues `wrap`'s expansion — two shapes answer their own counts. The
/// refusal row keeps the once-report: the same wrapper entered through
/// `outer` and directly from `main` reports the nested projection's
/// error once.
#[test]
fn the_loopless_callers_walk_requeues_the_nested_expansion() {
    let run_source =
        "struct pt { v: int, w: int }\nstruct tri { a: int, b: int, c: int }\n\nfn wrap[u](x: u) \
         -> int {\n  var total = 0\n  for comptime f in fields(u) {\n    total += 1\n  }\n  \
         total\n}\n\nfn outer[v](x: v, y: v) -> int {\n  wrap(x) + wrap(y)\n}\n\nfn main() -> () \
         {\n  println(outer(pt { v: 1, w: 2 }, pt { v: 3, w: 4 }).show())\n  println(outer(tri { \
         a: 1, b: 2, c: 3 }, tri { a: 4, b: 5, c: 6 }).show())\n}\n";
    for mode in ["", "--no-cache"] {
        let dir = workdir("loopless-caller");
        let path = dir.join("loopless_caller.ds");
        fs::write(&path, run_source).expect("the fixture writes");
        let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
        command
            .arg("run")
            .arg(&path)
            .env("DS_CACHE", dir.join("cache"));
        if !mode.is_empty() {
            command.arg(mode);
        }
        let out = run(&mut command, &dir);
        assert!(
            out.status.success(),
            "the loop-free caller's run passes ({mode}): {out:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "4\n6\n",
            "each entering shape re-queues its own nested expansion ({mode})"
        );
    }
    let refuse_source = "struct pt { v: int, w: int }\n\nfn wrap[u](x: u) -> string {\n  var out \
                         = \"\"\n  for comptime f in fields(u) {\n    for comptime g in \
                         fields(f.type) {\n      out += g.name\n    }\n  }\n  out\n}\n\nfn \
                         outer[v](x: v) -> string {\n  wrap(x)\n}\n\nfn main() -> () {\n  \
                         println(outer(pt { v: 1, w: 2 }))\n  println(wrap(pt { v: 1, w: 2 \
                         }))\n}\n";
    let dir = workdir("loopless-caller-refusal");
    let path = dir.join("loopless_caller_refusal.ds");
    fs::write(&path, refuse_source).expect("the fixture writes");
    let out = Command::new(env!("CARGO_BIN_EXE_ds"))
        .arg("check")
        .arg(&path)
        .env("DS_CACHE", dir.join("cache"))
        .output()
        .expect("the binary runs");
    let _ = fs::remove_dir_all(&dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "the nested projection's refusal fires: {stderr}"
    );
    assert_eq!(
        stderr.matches("error[").count(),
        1,
        "the copies share their spans and report once: {stderr}"
    );
    assert!(
        stderr.contains("this field's type is `int`"),
        "the refusal names the concrete field type: {stderr}"
    );
}

/// The ord seam inside a per-instance copy keys its own instance: two
/// entering shapes whose lists hold same-shaped elements (one integer
/// word each) carry different ord impls, and the copy-local `.sort()`
/// bakes its own shape's comparator — the key reading only the
/// body-wide bound rows would share one instance body and sort both
/// shapes by the first entering shape's order. Served and fresh agree.
#[test]
fn the_copy_local_ord_seam_keys_its_own_instances() {
    let source =
        "struct ia { w: int }\nstruct ca { w: int }\n\nimpl ord for ia {\n  fn compare(self, \
         other: Self) -> int { self.w.compare(other.w) }\n}\nimpl ord for ca {\n  fn \
         compare(self, other: Self) -> int { other.w.compare(self.w) }\n}\n\nstruct si { v: \
         list[ia] }\nstruct sc { v: list[ca] }\n\nfn probe[t](p: t) -> t {\n  var q = p\n  for \
         comptime f in fields(t) {\n    q.[f.name] = q.[f.name].sort()\n  }\n  q\n}\n\nfn \
         at_ia(xs: list[ia], i: int) -> int {\n  const cellrow = xs.get(i)\n  cellrow.ok((x: ia) \
         => x.w).unwrap_or(-1)\n}\n\nfn at_ca(xs: list[ca], i: int) -> int {\n  const cellrow = \
         xs.get(i)\n  cellrow.ok((x: ca) => x.w).unwrap_or(-1)\n}\n\nfn main() -> () {\n  const a \
         = probe(si { v: [ia { w: 2 }, ia { w: 1 }] })\n  println(\"${at_ia(a.v, 0)}\")\n  const \
         c = probe(sc { v: [ca { w: 2 }, ca { w: 1 }] })\n  println(\"${at_ca(c.v, 0)}\")\n}\n";
    for mode in ["", "--no-cache"] {
        let dir = workdir("ord-copy-key");
        let path = dir.join("ord_copy_key.ds");
        fs::write(&path, source).expect("the fixture writes");
        let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
        command
            .arg("run")
            .arg(&path)
            .env("DS_CACHE", dir.join("cache"));
        if !mode.is_empty() {
            command.arg(mode);
        }
        let out = run(&mut command, &dir);
        assert!(
            out.status.success(),
            "the ord-copy-key run passes ({mode}): {out:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "1\n2\n",
            "each shape sorts by its own ord impl ({mode})"
        );
    }
}

/// A copy-local generic call's served bound keys the evidence chain it
/// stages: two entering shapes whose fields carry same-shaped atoms
/// with different `shows` impls hand distinct served instances to a
/// callee whose frame reads its bound dispatch from the staged words,
/// and the entering copy bakes each shape's own chain — the fold
/// reading only the callee's transitive key would share one instance
/// body and stage the first shape's chain for both. The body-wide twin
/// keeps its runtime form (the frame's own evidence slot, staged by the
/// entering site). Served and fresh agree.
#[test]
fn a_served_copy_local_bound_keys_the_staged_evidence_chain() {
    let copy_local = "struct ia { w: int }\nstruct ca { w: char }\ntrait shows { fn show(self) -> \
                      string }\nimpl shows for ia { fn show(self) -> string { \"i\" } }\nimpl \
                      shows for ca { fn show(self) -> string { \"c\" } }\n\nstruct si { v: ia \
                      }\nstruct sc { v: ca }\n\nfn teller[t: shows](x: t) -> string { x.show() \
                      }\n\nfn probe[t](p: t) -> string {\n  var out = \"\"\n  for comptime f in \
                      fields(t) {\n    out += teller(p.[f.name])\n  }\n  out\n}\n\nfn main() -> \
                      () {\n  println(probe(si { v: ia { w: 1 } }))\n  println(probe(sc { v: ca { \
                      w: 'z' } }))\n}\n";
    let body_wide = "struct ia { w: int }\nstruct ca { w: char }\ntrait shows { fn show(self) -> \
                     string }\nimpl shows for ia { fn show(self) -> string { \"i\" } }\nimpl \
                     shows for ca { fn show(self) -> string { \"c\" } }\n\nstruct si { v: ia \
                     }\nstruct sc { v: ca }\n\nfn teller[t: shows](x: t) -> string { x.show() \
                     }\n\nfn probe[t: shows](p: t) -> string { teller(p) }\n\nfn main() -> () {\n  \
                     println(probe(ia { w: 1 }))\n  println(probe(ca { w: 'z' }))\n}\n";
    let cases = [
        (
            copy_local,
            "i\nc\n",
            "the copy-local site stages its own chain",
        ),
        (
            body_wide,
            "i\nc\n",
            "the body-wide site reads the frame's own evidence slot",
        ),
    ];
    for (index, (source, golden, note)) in cases.into_iter().enumerate() {
        for mode in ["", "--no-cache"] {
            let dir = workdir("served-bound-key");
            let path = dir.join(format!("served_bound_key{index}.ds"));
            fs::write(&path, source).expect("the fixture writes");
            let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
            command
                .arg("run")
                .arg(&path)
                .env("DS_CACHE", dir.join("cache"));
            if !mode.is_empty() {
                command.arg(mode);
            }
            let out = run(&mut command, &dir);
            assert!(
                out.status.success(),
                "the served-bound-key run passes ({note}, {mode}): {out:?}"
            );
            assert_eq!(
                String::from_utf8_lossy(&out.stdout),
                golden,
                "each shape stages its own chain ({note}, {mode})"
            );
        }
    }
}

/// A copy-local directed label rides the folded types: two entering
/// shapes whose fields hold applications of one payloaded generic enum
/// key apart through the applications' own case atoms (the union key
/// the instance fold carries), so each shape's match arms bake their
/// own application's tags — a shared body would test the first
/// application's payload tag and the second shape's value fall through
/// the catchall-free chain. Unit-case atoms are shared across
/// applications, so no shape pair can diverge on the directed record
/// alone; the pin keeps the door observable anyway. Served and fresh
/// agree.
#[test]
fn copy_local_directed_labels_bake_their_own_applications_tags() {
    let source = "enum pg[t] { big(t), tiny }\nstruct ia { w: int }\nstruct ca { w: char \
                  }\nstruct da { v: pg[ia] }\nstruct dc { v: pg[ca] }\n\nfn probe[t](p: t) -> \
                  string {\n  var out = \"\"\n  for comptime f in fields(t) {\n    match \
                  p.[f.name] {\n      big(_) => { out += \"b\" }\n      tiny => { out += \"t\" \
                  }\n    }\n  }\n  out\n}\n\nfn main() -> () {\n  println(probe(da { v: tiny \
                  }))\n  println(probe(dc { v: big(ca { w: 'z' }) }))\n}\n";
    for mode in ["", "--no-cache"] {
        let dir = workdir("directed-tag-key");
        let path = dir.join("directed_tag_key.ds");
        fs::write(&path, source).expect("the fixture writes");
        let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
        command
            .arg("run")
            .arg(&path)
            .env("DS_CACHE", dir.join("cache"));
        if !mode.is_empty() {
            command.arg(mode);
        }
        let out = run(&mut command, &dir);
        assert!(
            out.status.success(),
            "the directed-tag-key run passes ({mode}): {out:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "t\nb\n",
            "each shape bakes its own application's tags ({mode})"
        );
    }
}

/// The site table one span re-records keeps every shape: a written
/// `for comptime` loop's copies re-record the copy-local call or
/// member dispatch at the same span, so the rows accumulate per span —
/// the old fold to one (callee, solved arguments) pair left every
/// earlier shape's expansion unqueued and the lowering refused DS4009
/// at the callee's own loop. The family rows: the free callee's two
/// shapes over one written loop, its structurally-identical but
/// distinct-atom pair (shape-class sharing never papered over the
/// missing seed), the member dispatch seeded per shape through the
/// generic impl member's own loop, and the copy-local call inside a
/// per-instance walk's own copy (one entering shape, both callee
/// shapes). The controls hold the old green: the two shapes at two
/// straight-line sites, and the same nominal type answering both
/// copies. Served and fresh agree.
#[test]
fn the_site_span_keeps_every_shape_the_written_copies_re_record() {
    let families: &[(&str, &str)] = &[
        (
            "struct inner { a: int, b: int }
struct nums2 { a: int, b: int }
struct two { l: inner, r: nums2 }

fn per_sum[t](p: t) -> int {
  var total = 0
  for comptime f in fields(t) {
    total += p.[f.name]
  }
  total
}

fn main() -> () {
  const x = two { l: inner { a: 1, b: 2 }, r: nums2 { a: 3, b: 4 } }
  for comptime f in fields(two) {
    println(per_sum(x.[f.name]).show())
  }
}
",
            "3\n7\n",
        ),
        (
            "struct inner { a: int, b: int }
struct inner2 { a: int, b: int }
struct two { l: inner, r: inner2 }

fn per_sum[t](p: t) -> int {
  var total = 0
  for comptime f in fields(t) {
    total += p.[f.name]
  }
  total
}

fn main() -> () {
  const x = two { l: inner { a: 1, b: 2 }, r: inner2 { a: 3, b: 4 } }
  for comptime f in fields(two) {
    println(per_sum(x.[f.name]).show())
  }
}
",
            "3\n7\n",
        ),
        (
            "struct inner { a: int, b: int }
struct nums2 { a: int, b: int }
struct slot[t] { item: t }
struct holder { one: slot[inner], two: slot[nums2] }

trait shows { fn show(self) -> string }

impl [t] shows for slot[t] {
  fn show(self) -> string {
    var total = 0
    for comptime f in fields(t) {
      total += self.item.[f.name]
    }
    total.show()
  }
}

fn main() -> () {
  const h = holder { one: slot { item: inner { a: 1, b: 2 } }, two: slot { item: nums2 { a: 3, b: \
             4 } } }
  for comptime f in fields(holder) {
    println(h.[f.name].show())
  }
}
",
            "3\n7\n",
        ),
        (
            "struct inner { a: int, b: int }
struct nums2 { a: int, b: int }
struct two { l: inner, r: nums2 }

fn per_sum[t](p: t) -> int {
  var total = 0
  for comptime f in fields(t) {
    total += p.[f.name]
  }
  total
}

fn mid[t](x: t) -> () {
  for comptime f in fields(t) {
    println(per_sum(x.[f.name]).show())
  }
}

fn main() -> () {
  mid(two { l: inner { a: 1, b: 2 }, r: nums2 { a: 3, b: 4 } })
}
",
            "3\n7\n",
        ),
        (
            "struct inner { a: int, b: int }
struct nums2 { a: int, b: int }
struct two { l: inner, r: nums2 }

fn per_sum[t](p: t) -> int {
  var total = 0
  for comptime f in fields(t) {
    total += p.[f.name]
  }
  total
}

fn main() -> () {
  const x = two { l: inner { a: 1, b: 2 }, r: nums2 { a: 3, b: 4 } }
  println(per_sum(x.l).show())
  println(per_sum(x.r).show())
}
",
            "3\n7\n",
        ),
        (
            "struct inner { a: int, b: int }
struct two { l: inner, r: inner }

fn per_sum[t](p: t) -> int {
  var total = 0
  for comptime f in fields(t) {
    total += p.[f.name]
  }
  total
}

fn main() -> () {
  const x = two { l: inner { a: 1, b: 2 }, r: inner { a: 3, b: 4 } }
  for comptime f in fields(two) {
    println(per_sum(x.[f.name]).show())
  }
}
",
            "3\n7\n",
        ),
    ];
    for (index, (source, golden)) in families.iter().enumerate() {
        for mode in ["", "--no-cache"] {
            let dir = workdir("site-shapes");
            let path = dir.join(format!("site_shape{index}.ds"));
            fs::write(&path, source).expect("the fixture writes");
            let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
            command
                .arg("run")
                .arg(&path)
                .env("DS_CACHE", dir.join("cache"));
            if !mode.is_empty() {
                command.arg(mode);
            }
            let out = run(&mut command, &dir);
            assert!(
                out.status.success(),
                "the shape row {index} runs ({mode}): {:?}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(
                String::from_utf8_lossy(&out.stdout),
                *golden,
                "the shape row {index} answers its own copies ({mode})"
            );
        }
    }
}
