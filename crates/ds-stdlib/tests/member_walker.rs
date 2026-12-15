//! The member body's per-instance walker: a generic impl member's body holds
//! one `for comptime f in fields(t)` loop over the impl's own type variable, so
//! each concrete entering shape's expansion unrolls the loop under that shape's
//! fields. Each copy reads its field through the member tier
//! (`self.item.[f.name].show()`), and the nested spelling projects a field
//! type's own fields (`fields(f.type)`) inside the same body. Two entering
//! shapes with different field sets and per-field impls answer their own
//! copies: the check, the lowering, the module round trip, and the run.

use ds_diag::{Files, human};
use ds_lower::lower;
use ds_meta::analyze_owned;
use ds_mod::{Hash128, read, write};
use ds_parse::parse;
use ds_stdlib::{AMBIENT_FILE, AMBIENT_SOURCE};
use ds_vm::{FrameAnswer, ModuleRegistry, Platform, Value, Vm, loader, native};

/// The two shapes: `na` carries two `ia` fields, `cw` one `ca` field, and the
/// per-field `show` impls differ, so a body-wide walk cannot answer for both.
const WALKER: &str = r#"struct ia { w: int }
struct ca { w: char }

trait shows { fn show(self) -> string }
impl shows for ia { fn show(self) -> string { "i" } }
impl shows for ca { fn show(self) -> string { "c" } }

struct na { a: ia, b: ia }
struct cw { c: ca }

trait rows {
  fn labels(self) -> string
  fn deep(self) -> string
}
impl rows for na {
  fn labels(self) -> string { "" }
  fn deep(self) -> string { "" }
}
impl rows for cw {
  fn labels(self) -> string { "" }
  fn deep(self) -> string { "" }
}

struct box2[t] { item: t }

impl [t: rows] rows for box2[t] {
  fn labels(self) -> string {
    var out = ""
    for comptime f in fields(t) {
      out += self.item.[f.name].show()
    }
    out
  }
  fn deep(self) -> string {
    var out = ""
    for comptime f in fields(t) {
      for comptime g in fields(f.type) {
        out += f.name + self.item.[f.name].[g.name].show()
      }
    }
    out
  }
}

fn main() -> int {
  const a: box2[na] = box2 { item: na { a: ia { w: 1 }, b: ia { w: 2 } } }
  const c: box2[cw] = box2 { item: cw { c: ca { w: 'z' } } }
  println(a.labels())
  println(c.labels())
  println(a.deep())
  println(c.deep())
  0
}
"#;

/// Parse the merged ambient beside the walker probe and run the run path's
/// analyze entry (the derive expansion over the raw trees) so an ambient
/// carrying a derive lowers expanded, then check the pair.
fn checked() -> (Files, ds_check::Analyzed) {
    let mut files = Files::new();
    let ambient = files.add_source(AMBIENT_FILE, AMBIENT_SOURCE);
    let id = files.add_source("member_walker.ds", WALKER);
    let asts = vec![
        std::sync::Arc::new(parse(&files, ambient).expect("the ambient parses")),
        std::sync::Arc::new(parse(&files, id).expect("the probe parses")),
    ];
    let analyzed = analyze_owned(&files, asts, &[]);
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
    (files, analyzed)
}

#[test]
fn the_member_bodys_walker_serves_each_shapes_fields() {
    let (_files, analyzed) = checked();
    let lowered = lower(
        "member_walker",
        Hash128::compute(WALKER.as_bytes()),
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
        vm.run("member_walker", "main", &[]),
        Ok(FrameAnswer::one(Value::I64(0))),
        "the unit entry result"
    );
    assert_eq!(
        String::from_utf8_lossy(vm.captured_output()).trim(),
        "ii\nc\na1b2\ncz",
        "each entering shape walks its own fields and its own per-field impls"
    );
}
