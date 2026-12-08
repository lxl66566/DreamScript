//! The member instance machinery the per-instance member copies (card
//! 145-5) ride: a generic impl member entered by a concrete shape plans
//! one instance body for its shape key — keyed by the impl item, the
//! member name, and the entering shape — and the pushed body carries the
//! expansion scope the checker seeded for the site, so a per-instance
//! `for comptime` loop inside the member body unrolls under each
//! entering shape. The walker pin answers such a body over two shapes,
//! once through the served artifacts and once bypassing every cache. The
//! refusal pin holds the remaining door in the trait default body's
//! class: a `for comptime` loop over the trait's own `Self` variable
//! inside a declared default body checks clean (the once-check never
//! instantiates it) and refuses at the default body's own ONE Raw-word
//! entry, which every trait plans for the runtime dispatch table and
//! lowers over the trait's variables — its per-shape instance plans and
//! carries the scope too, but the entry ahead of it refuses first. The
//! override pin holds the same door against a monomorphic impl's spelled
//! body: the site's shape checks through the spelled body alone, so the
//! trait's default-body entry owns the refusal by itself.
//! The interpolation pin enters the same bodies through a hole's implicit
//! `show` dispatch — its own member site — so the seeding covers that
//! door too, while a monomorphic `show` body keeps its own lowering.

use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Output},
};

mod support;

fn workdir(name: &str) -> PathBuf {
    support::guarded_dir(&format!("ds-cli-member-run-door-{name}-"))
}

/// Runs the command, removes the working directory, answers the
/// process output.
fn run(command: &mut Command, dir: &PathBuf) -> Output {
    let out = command.output().expect("the binary runs");
    let _ = fs::remove_dir_all(dir);
    out
}

/// A generic impl member over two concrete entering shapes: each shape
/// plans its own instance body (the shows evidence each body bakes
/// names its own impl), so the runs answer each shape's own impl.
#[test]
fn member_instances_plan_per_shape_bodies() {
    let source = "struct ia { w: int }\nstruct ca { w: char }\ntrait shows { fn show(self) -> \
                  string }\nimpl shows for ia { fn show(self) -> string { \"i\" } }\nimpl shows \
                  for ca { fn show(self) -> string { \"c\" } }\n\nstruct box2[t] { item: t \
                  }\n\nimpl [t: shows] shows for box2[t] {\n  fn show(self) -> string { \
                  self.item.show() }\n}\n\nfn main() -> () {\n  const a: box2[ia] = box2 { item: \
                  ia { w: 1 } }\n  const b: box2[ca] = box2 { item: ca { w: 'z' } }\n  \
                  println(a.show())\n  println(b.show())\n}\n";
    for mode in ["", "--no-cache"] {
        let dir = workdir("instances");
        let path = dir.join("member_instances.ds");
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
            "the two-shape member run passes ({mode}): {out:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "i\nc\n",
            "each entering shape plans its own instance body ({mode})"
        );
    }
}

/// A generic impl member whose body holds a per-instance `for comptime`
/// loop over the impl's own variable, entered by two concrete shapes:
/// each shape's expansion unrolls the loop under its own field set, so
/// the runs answer each shape's count through the served artifacts and
/// bypassing every cache alike.
#[test]
fn the_member_bodys_per_instance_loop_answers_per_shape() {
    let source = "struct na { a: int, b: int }\nstruct ca { w: int }\ntrait counts { fn \
                  count(self) -> string }\nimpl counts for na { fn count(self) -> string { \"na\" \
                  } }\nimpl counts for ca { fn count(self) -> string { \"ca\" } }\n\nstruct \
                  box2[t] { item: t }\n\nimpl [t: counts] counts for box2[t] {\n  fn count(self) \
                  -> string {\n    var n = 0\n    for comptime f in fields(t) {\n      n += 1\n    \
                  }\n    n.show()\n  }\n}\n\nfn main() -> () {\n  const a: box2[na] = box2 { \
                  item: na { a: 1, b: 2 } }\n  const c: box2[ca] = box2 { item: ca { w: 3 } }\n  \
                  println(a.count())\n  println(c.count())\n}\n";
    for mode in ["", "--no-cache"] {
        let dir = workdir("per-instance-loop");
        let path = dir.join("member_body_loop.ds");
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
            "the two-shape member loop run passes ({mode}): {out:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "2\n1\n",
            "each entering shape's expansion unrolls its own field set ({mode})"
        );
    }
}

/// A generic impl member whose body only calls a free generic wrapper
/// holding the per-instance loop: the member seeds its own expansion per
/// entering shape, and that walk re-records the wrapper's call under the
/// shape, which re-queues the wrapper's own expansion — the run answers
/// each shape's count through the served artifacts and bypassing every
/// cache alike.
#[test]
fn the_member_bodys_generic_call_expands_the_callees_per_instance_loop() {
    let source = "struct pt { v: int, w: int }\nstruct tri { a: int, b: int, c: int }\n\nstruct \
                  box2[t] { item: t }\n\nfn wrap[u](x: u) -> int {\n  var total = 0\n  for \
                  comptime f in fields(u) {\n    total += 1\n  }\n  total\n}\n\nimpl [t] box2[t] \
                  {\n  fn total(self) -> int {\n    wrap(self.item) * 100 + wrap(self.item)\n  \
                  }\n}\n\nfn main() -> () {\n  const b: box2[pt] = box2 { item: pt { v: 1, w: 2 } \
                  }\n  const c: box2[tri] = box2 { item: tri { a: 1, b: 2, c: 3 } }\n  \
                  println(\"${b.total()} ${c.total()}\")\n}\n";
    for mode in ["", "--no-cache"] {
        let dir = workdir("nested-wrapper");
        let path = dir.join("member_nested_wrapper.ds");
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
            "the member wrapper run passes ({mode}): {out:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "202 303\n",
            "the walk re-queues the wrapper's own expansion per shape ({mode})"
        );
    }
}

/// A generic free fn whose only edge to a loop-holding member body is a
/// variable-receiver member dispatch: the check accepts the program (the
/// dispatch resolves onto the generic impl per entering shape), and the
/// run refuses at the lowering — the wrapper's body is a runtime-evidence
/// demand source naming the member, so the member's ONE Raw-word body
/// plans at its own declaration and the per-instance loop inside that
/// body refuses. The program spells no concrete dispatch site into the
/// member, so no per-shape expansion seeds and the demand keeps the
/// declaration-side plan (a shape-carrying site defers it — see the
/// demanded-chains pin); behind this door stand two more recorded ones,
/// the one-word evidence boundary and the transit seeding, which the
/// comptime-demand card records.
#[test]
fn the_generic_wrappers_member_dispatch_holds_the_door() {
    let source = "struct na { a: int, b: int }\nstruct ca { w: int }\ntrait counts { fn \
                  count(self) -> string }\nimpl counts for na { fn count(self) -> string { \"na\" \
                  } }\nimpl counts for ca { fn count(self) -> string { \"ca\" } }\n\nstruct \
                  box2[t] { item: t }\n\nimpl [t: counts] counts for box2[t] {\n  fn count(self) \
                  -> string {\n    var n = 0\n    for comptime f in fields(t) {\n      n += 1\n    \
                  }\n    n.show()\n  }\n}\n\nfn wrap[u: counts](b: box2[u]) -> string { b.count() \
                  }\n\nfn main() -> () {\n  const a: box2[na] = box2 { item: na { a: 1, b: 2 } \
                  }\n  const c: box2[ca] = box2 { item: ca { w: 3 } }\n  println(wrap(a))\n  \
                  println(wrap(c))\n}\n";
    let dir = workdir("wrapper-member-dispatch");
    let path = dir.join("wrapper_member_dispatch.ds");
    fs::write(&path, source).expect("the fixture writes");
    let out = Command::new(env!("CARGO_BIN_EXE_ds"))
        .arg("check")
        .arg(&path)
        .env("DS_CACHE", dir.join("cache"))
        .output()
        .expect("the binary runs");
    assert!(
        out.status.success(),
        "the wrapper dispatch checks clean (stderr: {})",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = Command::new(env!("CARGO_BIN_EXE_ds"))
        .arg("run")
        .arg(&path)
        .env("DS_CACHE", dir.join("cache"))
        .output()
        .expect("the binary runs");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "the lowering refuses: {stderr}");
    assert!(
        stderr.contains("only a concrete entering shape projects the loop's fields"),
        "the refusal names the ONE body's own door: {stderr}"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// A per-instance-only member demanded impl-blindly by a wrapper whose
/// evidence demand rides the wrapped element, entered both directly
/// (concrete sites seeding the checker's per-shape expansions) and
/// through the wrapper: the demand plans no ONE Raw-word body for the
/// loop-holding member (the element hop's chains name the element impls'
/// declared bodies), the wrapper's own dispatches ride the evidence
/// slots, and the run answers each shape through the served artifacts
/// and bypassing every cache alike.
#[test]
fn the_demanded_per_instance_member_serves_its_chains_per_shape() {
    let source = "struct na { a: int }\nstruct ca { w: int }\ntrait counts { fn count(self) -> \
                  string }\nimpl counts for na { fn count(self) -> string { \"na\" } }\nimpl \
                  counts for ca { fn count(self) -> string { \"ca\" } }\n\nstruct box2[t] { item: \
                  t }\n\nimpl [t: counts] counts for box2[t] {\n  fn count(self) -> string {\n    \
                  var n = 0\n    for comptime f in fields(t) {\n      n += 1\n    }\n    \
                  n.show()\n  }\n}\n\nfn wrap[u: counts](b: box2[u]) -> string { b.item.count() \
                  }\n\nfn main() -> () {\n  const a: box2[na] = box2 { item: na { a: 1 } }\n  \
                  const c: box2[ca] = box2 { item: ca { w: 3 } }\n  println(a.count())\n  \
                  println(c.count())\n  println(wrap(a))\n  println(wrap(c))\n}\n";
    for mode in ["", "--no-cache"] {
        let dir = workdir("demanded-chains");
        let path = dir.join("demanded_chains.ds");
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
            "the demanded per-instance member run passes ({mode}): {out:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "1\n1\nna\nca\n",
            "the static sites answer per shape and the wrapper's chains serve the element impls \
             ({mode})"
        );
    }
}

/// A generic impl's `show` body holding a per-instance loop, entered
/// only through an interpolation hole: the hole's implicit dispatch
/// seeds the expansion like a written `.show()` site, so each entering
/// shape's copy unrolls its own field set and lowers under it.
#[test]
fn the_interpolation_holes_show_dispatch_unrolls_the_member_bodys_loop() {
    let source =
        "struct na { a: int, b: int }\nstruct ca { w: int }\n\ntrait shows { fn show(self) -> \
         string }\nimpl shows for na { fn show(self) -> string { \"na\" } }\nimpl shows for ca { \
         fn show(self) -> string { \"ca\" } }\n\nstruct box2[t] { item: t }\n\nimpl [t: shows] \
         shows for box2[t] {\n  fn show(self) -> string {\n    var total = 0\n    for comptime f \
         in fields(t) {\n      total += 1\n    }\n    total.show()\n  }\n}\n\nfn main() -> () {\n  \
         const a: box2[na] = box2 { item: na { a: 1, b: 2 } }\n  const c: box2[ca] = box2 { item: \
         ca { w: 3 } }\n  println(\"a=${a}\")\n  println(\"c=${c}\")\n}\n";
    for mode in ["", "--no-cache"] {
        let dir = workdir("hole-show");
        let path = dir.join("hole_show_loop.ds");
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
            "the hole-entered member loop run passes ({mode}): {out:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "a=2\nc=1\n",
            "each entering shape's expansion unrolls its own field set ({mode})"
        );
    }
}

/// The same body's expansion refusal reached through the hole's dispatch:
/// the nested `fields(f.type)` projection walks the concrete field's type,
/// which no once-check reaches, so the hole-seeded expansion reports the
/// single copy's error once.
#[test]
fn the_interpolation_holes_expansion_reports_once_at_the_check() {
    let source = "struct pt { v: int }\n\ntrait shows { fn show(self) -> string }\nimpl shows for \
                  pt { fn show(self) -> string { \"p\" } }\n\nstruct box2[t] { item: t }\n\nimpl \
                  [t: shows] shows for box2[t] {\n  fn show(self) -> string {\n    for comptime f \
                  in fields(t) {\n      for comptime g in fields(f.type) {\n        \
                  println(f.name)\n      }\n    }\n    \"b\"\n  }\n}\n\nfn main() -> () {\n  \
                  const b: box2[pt] = box2 { item: pt { v: 1 } }\n  println(\"val=${b}\")\n}\n";
    let dir = workdir("hole-show-error");
    let path = dir.join("hole_show_error.ds");
    fs::write(&path, source).expect("the fixture writes");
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
        "the hole-seeded expansion refusal fires: {stderr}"
    );
    assert_eq!(
        stderr.matches("error[").count(),
        1,
        "the concrete shape's single copy reports once: {stderr}"
    );
    assert!(
        stderr.contains("this field's type is `int`"),
        "the refusal names the concrete field type: {stderr}"
    );
}

/// A monomorphic `show` body keeps its own lowering through the hole: its
/// `for comptime` loop projects the written struct's fields at the
/// once-check, so the seeding reaches no scope for it.
#[test]
fn a_monomorphic_show_body_keeps_its_own_lowering_through_the_hole() {
    let source = "struct pt { a: int, w: char }\n\ntrait shows { fn show(self) -> string }\nimpl \
                  shows for pt {\n  fn show(self) -> string {\n    var out = \"\"\n    for \
                  comptime f in fields(pt) {\n      out += f.name\n    }\n    out\n  }\n}\n\nfn \
                  main() -> () {\n  const p = pt { a: 1, w: 'z' }\n  println(\"p=${p}\")\n}\n";
    for mode in ["", "--no-cache"] {
        let dir = workdir("hole-show-mono");
        let path = dir.join("hole_show_mono.ds");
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
            "the monomorphic show run passes ({mode}): {out:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "p=aw\n",
            "the written struct's fields project once ({mode})"
        );
    }
}

/// A trait's declared default body holding a `for comptime` loop over
/// `Self`: the check accepts it (the once-check walks the body over
/// the trait's variable) and the run refuses at the default body's ONE
/// entry — the trait's runtime dispatch table plans that entry always
/// and it lowers over the trait's variables, so the concrete entering
/// shape's expansion cannot reach the lowering there.
#[test]
fn the_default_bodys_per_instance_loop_holds_the_door() {
    let source = "trait counts { fn how_many(self) -> int {\n  var total = 0\n  for comptime f in \
                  fields(Self) {\n    total += 1\n  }\n  total\n} }\n\nstruct pt { v: int \
                  }\n\nimpl counts for pt { }\n\nfn main() -> () {\n  const p = pt { v: 1 }\n  \
                  println(\"n=${p.how_many()}\")\n}\n";
    let dir = workdir("default-door");
    let path = dir.join("default_body_door.ds");
    fs::write(&path, source).expect("the fixture writes");
    let out = Command::new(env!("CARGO_BIN_EXE_ds"))
        .arg("check")
        .arg(&path)
        .env("DS_CACHE", dir.join("cache"))
        .output()
        .expect("the binary runs");
    assert!(
        out.status.success(),
        "the door source checks clean (stderr: {})",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = Command::new(env!("CARGO_BIN_EXE_ds"))
        .arg("run")
        .arg(&path)
        .env("DS_CACHE", dir.join("cache"))
        .output()
        .expect("the binary runs");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "the lowering refuses: {stderr}");
    assert!(
        stderr.contains("only a concrete entering shape projects the loop's fields"),
        "the refusal names its door: {stderr}"
    );
    let _ = fs::remove_dir_all(dir);
}

/// A generic impl member's per-instance loop unrolls at the check under
/// the entering site's concrete shape, so a body error only the unrolled
/// copy reaches reports once: the nested `fields(f.type)` projection
/// walks the concrete field's type, which the once-check never reaches
/// (it leaves the per-instance loop unexpanded).
#[test]
fn the_member_bodys_expansion_reports_once_at_the_check() {
    let source = "struct pt { v: int }\n\ntrait shows { fn show(self) -> string }\nimpl shows for \
                  pt { fn show(self) -> string { \"p\" } }\n\nstruct box2[t] { item: t }\n\nimpl \
                  [t: shows] shows for box2[t] {\n  fn show(self) -> string {\n    for comptime f \
                  in fields(t) {\n      for comptime g in fields(f.type) {\n        \
                  println(f.name)\n      }\n    }\n    self.item.show()\n  }\n}\n\nfn main() -> \
                  () {\n  const b: box2[pt] = box2 { item: pt { v: 1 } }\n  println(b.show())\n}\n";
    let dir = workdir("member-body-error");
    let path = dir.join("member_body_error.ds");
    fs::write(&path, source).expect("the fixture writes");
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
        "the expansion refusal fires: {stderr}"
    );
    assert_eq!(
        stderr.matches("error[").count(),
        1,
        "the concrete shape's single copy reports once: {stderr}"
    );
    assert!(
        stderr.contains("this field's type is `int`"),
        "the refusal names the concrete field type: {stderr}"
    );
}

/// A monomorphic impl overriding a trait's declared default body: the
/// spelled body serves the site under its ONE shape, so the check walks
/// no default body under the site's shape — the never-served body's
/// unrolled copy stays out of the diagnostics. The trait's own
/// dispatch-table entry still lowers the default body over its
/// variables, so the run keeps the default body's door.
#[test]
fn a_monomorphic_override_checks_through_the_spelled_body_alone() {
    let source = "struct pt { v: int }\n\ntrait shows { fn show(self) -> string {\n  for comptime \
                  f in fields(Self) {\n    for comptime g in fields(f.type) {\n      \
                  println(f.name)\n    }\n  }\n  \"t\"\n} }\n\nimpl shows for pt { fn show(self) \
                  -> string { \"p\" } }\n\nfn main() -> () {\n  const p = pt { v: 1 }\n  \
                  println(p.show())\n}\n";
    let dir = workdir("mono-override");
    let path = dir.join("mono_override.ds");
    fs::write(&path, source).expect("the fixture writes");
    let out = Command::new(env!("CARGO_BIN_EXE_ds"))
        .arg("check")
        .arg(&path)
        .env("DS_CACHE", dir.join("cache"))
        .output()
        .expect("the binary runs");
    assert!(
        out.status.success(),
        "the override site checks through the spelled body alone (stderr: {})",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = Command::new(env!("CARGO_BIN_EXE_ds"))
        .arg("run")
        .arg(&path)
        .env("DS_CACHE", dir.join("cache"))
        .output()
        .expect("the binary runs");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "the trait's default-body entry keeps the door: {stderr}"
    );
    assert!(
        stderr.contains("only a concrete entering shape projects the loop's fields"),
        "the refusal names the default body's own entry: {stderr}"
    );
    let _ = fs::remove_dir_all(&dir);
}
