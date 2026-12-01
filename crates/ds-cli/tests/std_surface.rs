//! The @std string-separator and numeric-face surfaces end to end
//! through `ds run`: `join`/`split` take a string separator beside the
//! char (the checked union parameter re-spans every argument into the
//! separator's whole staging span, an empty string splitting per
//! char), and `abs` joins the int width on the float face's spelling —
//! the solved argument type picks the numeric instance. What the
//! fixtures pin:
//!
//! - split slices per the separator's text, per the char, and per char under the empty string; a
//!   union-typed separator variable calls like a direct literal.
//! - join renders the neighbors around either separator spelling.
//! - int abs answers the magnitude (the `i64::MIN` trapping with the arithmetic family's overflow),
//!   float abs the IEEE absolute value, both off the one `abs` spelling.
//! - a separator outside `char | string` refuses at the check; a non-numeric `abs` argument accepts
//!   at the check and refuses at the call's lowering, naming the numeric instances.

use std::{env, fs, path::PathBuf, process::Command};

mod support;

fn ds() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ds"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.env("DS_CACHE", test_cache());
    command
}

/// A private per-thread script-cache root: spawned runs never read or
/// write a real user cache directory, and the thread's exit removes it.
fn test_cache() -> PathBuf {
    support::shared_dir("ds-cli-stdface-cache-")
}

/// Writes `source` to a scratch file and runs it, answering (status,
/// stdout, stderr).
fn run_source(source: &str) -> (std::process::ExitStatus, String, String) {
    let dir = support::guarded_dir("ds-cli-stdface-src-");
    let path = dir.join("stdface_main.ds");
    fs::write(&path, source).expect("scratch source writes");
    let out = ds().arg("run").arg(&path).output().expect("ds run spawns");
    (
        out.status,
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn show_list(xs: &str) -> String {
    format!(
        r#"fn show_list (xs: list[string]) -> () {{
  var out = ""
  var i = 0
  while i < xs.len() {{
    if i > 0 {{ out = "${{out}}|" }}
    out = "${{out}}${{xs.get(i).unwrap_or("")}}"
    i += 1
  }}
  println(out)
}}

{xs}
"#
    )
}

#[test]
fn split_takes_the_string_separator_beside_the_char() {
    let (status, stdout, stderr) = run_source(&show_list(
        r#"fn main() -> () {
  show_list("a,b;c".split(","))
  show_list("a,b;c".split(','))
  show_list("do.or.re".split(""))
  var sep = ","
  show_list("x,y".split(sep))
}
"#,
    ));
    assert!(status.success(), "the split spellings run clean: {stderr}");
    assert_eq!(
        stdout, "a|b;c\na|b;c\nd|o|.|o|r|.|r|e\nx|y\n",
        "the string, char, empty (per-char), and union-variable separators answer alike"
    );
}

#[test]
fn the_join_member_takes_the_string_separator_beside_the_char() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> () {
  println(["a", "b"].join("-"))
  println(["a", "b"].join('-'))
  var sep = "--"
  println(["a", "b", "c"].join(sep))
  println(list[string]().join(","))
}
"#,
    );
    assert!(status.success(), "the join spellings run clean: {stderr}");
    assert_eq!(stdout, "a-b\na-b\na--b--c\n\n");
}

#[test]
fn a_separator_outside_the_union_refuses_at_the_check() {
    let (status, _stdout, stderr) = run_source(
        r#"fn main() -> () {
  println(str("a,b".split(5)))
}
"#,
    );
    assert!(!status.success(), "an int separator refuses");
    assert!(
        stderr.contains("not contained in `string | char`"),
        "the containment refusal names the separator union: {stderr}"
    );
}

#[test]
fn abs_joins_the_int_width_on_the_float_face() {
    let (status, stdout, stderr) = run_source(
        r"fn main() -> () {
  println(str((-5).abs()))
  println(str((0 - 9).abs()))
  println(str((0.0 - 2.5).abs()))
  println(str(3.5.abs()))
}
",
    );
    assert!(status.success(), "the abs spellings run clean: {stderr}");
    assert_eq!(stdout, "5\n9\n2.5\n3.5\n");
}

#[test]
fn the_int_magnitude_traps_at_the_words_floor() {
    let (status, _stdout, stderr) = run_source(
        r"fn main() -> () {
  println(str((-9223372036854775807 - 1).abs()))
}
",
    );
    assert!(!status.success(), "the i64::MIN magnitude stops the run");
    assert!(
        stderr.contains("integer overflow"),
        "the trap fires: {stderr}"
    );
}

#[test]
fn the_format_family_answers_over_the_builtin_faces() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> () {
  const n = 255
  const zero = 0
  const neg = -26
  println(3.14159.str_fixed(2))
  println((1.0 / 3.0).str_fixed(4))
  println(2.0.str_fixed(0))
  println(n.hex())
  println(zero.hex())
  println(neg.hex())
  println("7".pad_left(3, '0'))
  println("abc".pad_left(2, '0'))
  println("7".pad_right(3, '.'))
}
"#,
    );
    assert!(status.success(), "the format family runs clean: {stderr}");
    assert_eq!(
        stdout, "3.14\n0.3333\n2\nff\n0\n-1a\n007\nabc\n7..\n",
        "the fixed-point width, the hex digits, and the two alignments answer"
    );
}

/// The format family's member spellings live behind the core's private
/// seams: a bare call refuses as an unknown name whose did-you-mean
/// spells the member form.
#[test]
fn the_format_family_free_spellings_name_the_member_form() {
    for (call, hint) in [
        ("hex(255)", "did you mean the member form `n.hex()`"),
        (
            "pad_left(\"7\", 3, '0')",
            "did you mean the member form `s.pad_left(width, pad)`",
        ),
        (
            "pad_right(\"7\", 3, '.')",
            "did you mean the member form `s.pad_right(width, pad)`",
        ),
    ] {
        let (status, _stdout, stderr) =
            run_source(&format!("fn main() -> () {{\n  println({call})\n}}\n"));
        assert!(
            !status.success(),
            "the retired free spelling `{call}` refuses"
        );
        assert!(
            stderr.contains("DS2004") && stderr.contains(hint),
            "the refusal names the member spelling for `{call}`: {stderr}"
        );
    }
}

#[test]
fn a_non_numeric_abs_argument_refuses_at_the_check() {
    let (status, _stdout, stderr) = run_source(
        r#"fn main() -> () {
  println(str("s".abs()))
}
"#,
    );
    assert!(!status.success(), "a string receiver refuses at the call");
    assert!(
        stderr.contains("DS2013") && stderr.contains("no method `abs` accepts receiver `string`"),
        "the refusal names the member tier's owners: {stderr}"
    );
}

#[test]
fn the_zero_copy_view_answers_over_the_string_and_the_view() {
    let (status, stdout, stderr) = run_source(
        r#"fn main() -> () {
  const base = "hello, dreamscript world"
  match base.view(7, 12) {
    none => println("no view")
    v => {
      println("${v.len()} ${v.char_at(0).unwrap_or('?')} ${v.text()}")
      println("${v.eq("dream")} ${v.eq("world")}")
      match v.slice(0, 5) {
        none => println("no slice")
        s => println("${s.text()} ${s.len()}")
      }
      match v.slice(0, 9) {
        none => println("beyond-the-view slice refused")
        s => println("unreachable ${s.text()}")
      }
    }
  }
  match base.view(20, 99) {
    none => println("range refused")
    v => println("unreachable ${v.len()}")
  }
}
"#,
    );
    assert!(status.success(), "the view face runs clean: {stderr}");
    assert_eq!(
        stdout, "5 d dream\ntrue false\ndream 5\nbeyond-the-view slice refused\nrange refused\n",
        "the view's construction, length, checked read, slice, equality, and text answer"
    );
}

/// The zero-copy view's member spellings live behind the core's private
/// seams: the constructor's bare spelling refuses as an unknown name
/// whose did-you-mean spells the member form, the prefixed view seams
/// keep the boundary refusal with their hints.
#[test]
fn the_view_free_spellings_name_the_member_form() {
    for (call, code, hint) in [
        (
            "view(\"abc\", 0, 1)",
            "DS2004",
            "did you mean the member form `s.view(start, end)`",
        ),
        ("view_len(v)", "DS4017", "`v.len()`"),
        ("view_char_at(v, 0)", "DS4017", "`v.char_at(i)`"),
        ("view_slice(v, 0, 1)", "DS4017", "`v.slice(start, end)`"),
        ("view_eq(v, \"a\")", "DS4017", "`v.eq(other)`"),
        ("view_text(v)", "DS4017", "`v.text()`"),
    ] {
        let (status, _stdout, stderr) = run_source(&format!(
            "fn main() -> () {{\n  match \"abc\".view(0, 1) {{\n    none => {{}}\n    v => \
             println(str({call}))\n  }}\n}}\n"
        ));
        assert!(
            !status.success(),
            "the retired free spelling `{call}` refuses"
        );
        assert!(
            stderr.contains(code) && stderr.contains(hint),
            "the refusal names the member spelling for `{call}`: {stderr}"
        );
    }
}
