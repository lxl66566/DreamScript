//! The member instance machinery the per-instance member copies (card
//! 145-5) ride: a generic impl member entered by two concrete shapes
//! plans one instance body per solved shape today — the instance keyed
//! by the impl item, the member name, and the entering shape — so the
//! per-instance loop inside a member body is the one missing fact, not
//! the instance planning. The refusal pin holds the door in the trait
//! default body's class: a `for comptime` loop over the trait's own
//! `Self` variable inside a declared default body checks clean (the
//! once-check never instantiates it) and refuses at the ONE body's
//! lowering, the same door the impl member's pin in the seam suite
//! holds — the default body's per-shape story runs over the trait's
//! `Self` variable, so its expansion key names the trait's own
//! declaration, not a walked fn's definition.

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

/// A trait's declared default body holding a `for comptime` loop over
/// `Self`: the check accepts it (the once-check walks the body over
/// the trait's variable) and the run refuses — the ONE body lowers
/// over its variables, the concrete entering shape's expansion being
/// the fact the door waits on.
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
