//! End-to-end `ds check` through the binary: the conformance corpus checks
//! clean as-is under the stdlib ambient, the plain fixtures stay self-contained under
//! `--no-ambient`, and the negative fixture reports its overlap and moved-then-used pair with
//! golden renderings.

use std::{
    env,
    fmt::Write,
    fs,
    process::{Command, Output},
};

mod support;

fn ds_check(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ds"))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("the ds binary builds with the test")
}

/// One or more corpus files staged beside a `ds.pkg`, the staged paths
/// in order. The corpus pins the library grammar — order-independent
/// top-level bindings, cross-file `pub` consumption — and the package
/// reading is that grammar's home: a bare file is the script entry,
/// whose run folds top-level bindings into the synthesized `main`, so
/// the gate checks the corpus in the package reading its semantics
/// require. Files staged into one root share the manifest, the
/// one-namespace package shape the corpus headers describe.
fn staged_corpus(names: &[&str]) -> Vec<std::path::PathBuf> {
    let dir = support::guarded_dir("ds-cli-check-corpus-pkg-");
    fs::write(
        dir.join("ds.pkg"),
        "name = \"corpus_gate\"\nversion = \"0.1.0\"\n",
    )
    .expect("the manifest writes");
    names
        .iter()
        .map(|name| {
            let source =
                fs::read_to_string(ds_corpus_path::file(name)).expect("the corpus file reads");
            let path = dir.join(name);
            fs::write(&path, source).expect("the staged source writes");
            path
        })
        .collect()
}

/// One corpus file's documented noise: the file checks with the ambient
/// (exit 0), stdout stays empty, and stderr prints exactly the staged
/// leftovers the corpus stage vocabulary owns — the printed
/// count is the pin; every diagnostic must name an item staged away from
/// `typecheck`, or the command would have failed.
fn assert_corpus_clean(file: &str, noise: usize) {
    let path = &staged_corpus(std::slice::from_ref(&file))[0];
    let out = ds_check(&["check", path.to_str().expect("corpus path is UTF-8")]);
    assert_eq!(out.status.code(), Some(0), "{file}");
    assert_eq!(out.stdout, [] as [u8; 0], "{file}");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(
        stderr.matches("error[").count(),
        noise,
        "{file}: staged leftovers changed: {stderr}"
    );
}

/// One library-staged corpus file's documented noise, checked in place:
/// the file sits under `conformance/library/` beside its own `ds.pkg`, so
/// no staging copy is needed — the beside-a-manifest signal reads it
/// library for every verb, and the assertions match `assert_corpus_clean`
/// (exit 0, empty stdout, the staged leftovers count as the pin).
fn assert_library_corpus_clean(rel: &str, noise: usize) {
    let path = ds_corpus_path::resolve(rel);
    let out = ds_check(&["check", path.to_str().expect("corpus path is UTF-8")]);
    assert_eq!(out.status.code(), Some(0), "{rel}");
    assert_eq!(out.stdout, [] as [u8; 0], "{rel}");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(
        stderr.matches("error[").count(),
        noise,
        "{rel}: staged leftovers changed: {stderr}"
    );
}

/// The corpus acceptance: the corpus files check clean as-is, the stdlib
/// ambient arriving as the package's first member. The documented noise
/// per file, all confined to items the header stages away from
/// `typecheck`:
///
/// * types_hybrid: zero noise — the json family and its parse_err ride the ambient's own enum and
///   reader (`get_port` narrows the json_object/json_int cases, `load` carries parse_err in its
///   union) — the io failure and the config type ride the ambient, the fallback's
///   `log`/`default_config`/`get` externs are the file's own.
/// * generics: the reject item's intended overlap plus the receiverless `to_json` member's call
///   spelling (`p.to_json()` falls to the free json writer's UFCS reading, its `json` parameter not
///   containing `point` — the member answers `point.to_json(p)`); the derive itself now synthesizes
///   clean, and the comptime `fields`/`type_name` items check clean under the ambient's reflection
///   vocabulary.
/// * syntax_ts_heart: run items only — the `.map` chain's partition seam (partition's one-`t`
///   signature keeps the error members in `users`, so the later field accesses name the union that
///   wants narrowing), the member-tier reduce over the poisoned chain leaves its lambda parameters
///   unbound, so the total binder's follow-ons name the chain's cascade, the union-tuple scrutinee
///   refuses once at the check's distribution gate (the check/lower lift — the arm-level follow-ons
///   collapse into it), and the two explicit `str` calls over a non-printable union name their
///   operand (the show dispatch the interpolation holes share); the config/rows readers resolve
///   through the file's own externs.
/// * linearity_modes_rc: run items only — the ambient's `open_file` is named apart from the file's
///   own `open` (the unknown-name pair), its `read_exact` answering the dot call over the file's
///   `file`-typed receiver with the `not contained` item (the file's face predates the ambient's;
///   `to_u32_le` refuses at lowering) and `u32`'s distinct width (the `.err` fallback meets
///   `lens.len()`'s int); the epoch suppresses the `empty`-typed follow-ons.
/// * effects_nursery: zero noise — the net failure taxonomy is ambient, the fetch union's record
///   and main's url list are the file's own, and the fetch/retry matches use member-test arms plus
///   the leftover page binder.
/// * range_for: zero noise — the for-over-range and `in` membership items are self-contained under
///   the ambient.
/// * pattern_dispatch: the one error is the file's own reject item (a value-tested member arm
///   closes no atom); the tutorial-pass regressions check clean against the ambient-owned io_err
///   (the tail `?` over the contained union included).
/// * while_cond_refs: zero noise — the dying string/list/deinit-claim while conditions are
///   self-contained under the ambient.
/// * nursery_surface: zero noise — the nursery items are self-contained under the ambient (the net
///   failure taxonomy and the cancel seam are ambient-owned).
/// * nursery_refusal: the one error is the file's own reject item (the conditional re-store of the
///   declared union kills the `is` narrow past the bracket, so the narrowed member read refuses).
/// * trait_default_refusal: the one error is the file's own reject item (the claim-carrying co-impl
///   keeping the consuming default body's borrowed-window escape, DS3005).
/// * tutorial_surface: zero noise — the interpolation and receiverless-default items are
///   self-contained under the ambient (the derive traits and `println` beside the primitives).
/// * shift_bitwise: the one error is the file's own reject item (the float `&` operand); the value,
///   precedence, and trap-edge items are self-contained under the ambient.
#[test]
fn the_corpus_checks_clean_under_the_stdlib_ambient() {
    assert_corpus_clean("box_surface.ds", 0);
    // zero noise — the real-program corpus file checks clean under
    // the ambient (every item run-stage, the data carried as locals of
    // main or as a fn answer, top-level value consts being outside the
    // lowering contract)
    assert_corpus_clean("real_json_csv_clean.ds", 0);
    // zero noise — the real-program corpus file checks clean under
    // the ambient (every item run-stage, the data carried as locals of
    // main or as a fn answer, top-level value consts being outside the
    // lowering contract)
    assert_corpus_clean("real_cli_tool.ds", 0);
    // zero noise — the real-program corpus file checks clean under
    // the ambient (every item run-stage, the data carried as locals of
    // main or as a fn answer, top-level value consts being outside the
    // lowering contract)
    assert_corpus_clean("real_rest_fetcher.ds", 0);
    // zero noise — the real-program corpus file checks clean under
    // the ambient (every item run-stage, the data carried as locals of
    // main or as a fn answer, top-level value consts being outside the
    // lowering contract)
    assert_corpus_clean("real_log_analysis.ds", 0);
    // zero noise — the real-program corpus file checks clean under
    // the ambient (every item run-stage, the data carried as locals of
    // main or as a fn answer, top-level value consts being outside the
    // lowering contract)
    assert_corpus_clean("real_expr_interpreter.ds", 0);
    // zero noise — the real-program corpus file checks clean under
    // the ambient (the fs programs confine every io leg to the argv
    // root, the binding program's extern declarations checking without
    // the artifact their run installs)
    assert_corpus_clean("real_dir_sync.ds", 0);
    // zero noise — the real-program corpus file checks clean under
    // the ambient
    assert_corpus_clean("real_format_convert.ds", 0);
    // zero noise — the real-program corpus file checks clean under
    // the ambient
    assert_corpus_clean("real_build_script.ds", 0);
    // zero noise — the real-program corpus file checks clean under
    // the ambient
    assert_corpus_clean("real_native_binding.ds", 0);
    assert_corpus_clean("types_hybrid.ds", 0);
    assert_corpus_clean("generics_coherent_traits.ds", 2);
    // the syntax-stress fixture is library-shaped (its top-level const
    // and externs are declarations, not script statements), so it stages
    // under conformance/library/ beside its own ds.pkg and checks in
    // place — the same beside-a-manifest reading every verb takes
    assert_library_corpus_clean("../../conformance/library/syntax_ts_heart.ds", 9);
    assert_corpus_clean("linearity_modes_rc.ds", 9);
    assert_corpus_clean("effects_nursery.ds", 0);
    assert_corpus_clean("range_for.ds", 0);
    // the one error is the file's own reject item, the value-tested member arm
    assert_corpus_clean("pattern_dispatch.ds", 1);
    // zero noise — the two reject items and the for-in record-member
    // read moved to lists_refusal.ds, the affirmative file's items check
    // clean under the ambient, and main answers the join section's rows
    // under the run golden in conformance.rs
    assert_corpus_clean("lists_surface.ds", 0);
    // the two errors are the file's own reject items (the mixed-element
    // literal, the range-only `in` spelling); record_iteration stages
    // typecheck beside them, the for-in record-member read sitting
    // outside the M3 uop set (DS4009) on the file's check leg
    assert_corpus_clean("lists_refusal.ds", 2);
    // the one error is the file's own reject item (the union destructuring)
    assert_corpus_clean("tuples_surface.ds", 3);
    // the three errors are the file's own reject items (the union
    // destructuring, the past-the-arity projection, the positional
    // member write)
    // arguments); the `get` spelling item checks under the file's own
    // `get` extern (the ambient shed its dead declarations)
    assert_corpus_clean("maps_surface.ds", 1);
    // the one error is the file's own reject item (the non-optional
    // unwrap_or receiver); the run items ride the checked list reads
    assert_corpus_clean("extraction_family.ds", 1);
    // the one error is the file's own reject item (the extra argument at
    // an indirect fn-typed call); the defaults call and the widened
    // argument shapes are self-contained under the ambient, and the
    // inline-member items check clean with their lowering refusal as the
    // e2e pin
    assert_corpus_clean("calls_surface.ds", 1);
    // the one error is the file's own reject item (the wrong-receiver
    // dot-call); the dot-calls and field reads check clean and the
    // member bodies dispatch through the inherent seam
    assert_corpus_clean("inherent_impls.ds", 1);
    // the one error is the file's own reject item (the twice-consumed
    // seed's moved/used pair); the reversed-order and cross-file
    // consumption shapes ride the gate's two-file harness
    assert_corpus_clean("toplevel_consumption.ds", 1);
    // zero noise — the deinit surface runs self-contained under the
    // ambient
    assert_corpus_clean("deinit_surface.ds", 0);
    // zero noise — the while-cond Ref operands are loop-carried, so the
    // dying-string/list/deinit-claim items are self-contained under the
    // ambient
    assert_corpus_clean("while_cond_refs.ds", 0);
    // zero noise — the spawn/join/cancel/unioning items are
    // self-contained under the ambient
    assert_corpus_clean("nursery_surface.ds", 0);
    // the one error is the file's own reject item (the conditional
    // re-store of the declared union killing the narrow past the
    // bracket); the narrow maker and record check clean beside it
    assert_corpus_clean("nursery_refusal.ds", 1);
    // zero noise — the defaulted-parameter spellings are self-contained
    // under the ambient
    assert_corpus_clean("trait_defaults.ds", 0);
    // zero noise — the consuming default bodies' per-impl receiver facts
    // are self-contained under the ambient
    assert_corpus_clean("trait_default_consume.ds", 0);
    // the one error is the file's own reject item (the claim-carrying
    // co-impl keeping the consuming default body's borrowed-window
    // escape); the clean copyable sibling and the claim-carrying impl
    // check clean beside it
    assert_corpus_clean("trait_default_refusal.ds", 1);
    // zero noise — the list[record] items ride the ambient list surface
    assert_corpus_clean("records_lists.ds", 0);
    // zero noise — the generic impl heads and their nested dispatch are
    // self-contained under the ambient
    assert_corpus_clean("transitive_dispatch.ds", 0);
    // zero noise — the nursery teardown items are self-contained under
    // the ambient
    assert_corpus_clean("teardown_deinit.ds", 0);
    // zero noise — the tutorial's interpolation and
    // receiverless-default items are self-contained under the ambient
    assert_corpus_clean("tutorial_surface.ds", 0);
    // the one error is the file's own reject item (the float `&`
    // operand the integer table refuses)
    assert_corpus_clean("shift_bitwise.ds", 1);
    // zero noise — the annotated member's default() spellings and the
    // defaulting struct field are self-contained under the ambient
    assert_corpus_clean("derive_default_union.ds", 0);
    // zero noise — the pure-row helper admits at the comptime fence, and
    // `ds check` never runs the fence
    assert_corpus_clean("comptime_admission.ds", 0);
    // the five errors are the file's own reject items: the `pub import`
    // re-export, the `pub impl`, the two unknown `@std` modules their
    // paths name, and the missing `@std` selection; the tier spellings
    // and the clean `@std` selection check clean
    assert_corpus_clean("visibility_surface.ds", 5);
    // the nine errors are the file's own reject items (the eight
    // none-typed field spellings and the none-headed application); the
    // two optional spellings construct alike at a field and a case
    // slot (the ds-check conformance gate pins the reject class)
    assert_corpus_clean("none_fields.ds", 9);
    // the field paths, subscript stores, nestings, and the compound
    // operator over them check clean over the ambient members (the runs
    // are the conformance suite's whole-file golden, the traps the
    // ds-lower place_assign suite's)
    assert_corpus_clean("place_stores.ds", 0);
    // zero noise — the fallible io spellings extract their io_err classes
    // over the ambient taxonomy (the whole-file run golden sits beside)
    assert_corpus_clean("io_fallible.ds", 0);
    // the seven errors are the file's own reject items: the same-package
    // fn redeclaration of the ambient's `timeout`, the bare value-position
    // label as the unapplied generic, the three unknown-member spellings,
    // the ambiguous label naming both declarations, and the same-file
    // redeclaration — the call form, the directed spellings, and the
    // qualified timeout escape check clean beside the shadowing
    // declaration
    assert_corpus_clean("tag_resolution.ds", 7);
    // zero noise — the never faces check clean under the ambient's
    // zero-case enum: the diverging call sits in a block tail, an if
    // arm, a match arm, a handler body, and the generic abort arm
    assert_corpus_clean("never_surface.ds", 0);
    // the seven errors are the file's own reject items: the never-typed
    // binding annotation, parameter, field, payload, and case slot, the
    // non-diverging value against the never return, and the retired
    // wildcard return
    assert_corpus_clean("never_refusal.ds", 7);
    // zero noise — a single-case generic enum application's tagless span
    // reads off a struct field, a return, a tuple element, and the wider
    // union's tagless member, and a generic application atom compares in
    // every position (the whole-file run golden sits beside)
    assert_corpus_clean("tagless_application.ds", 0);
    // zero noise — a multi-case generic enum application's per-position
    // case atoms, the applied union member, and the generic fn instances
    assert_corpus_clean("generic_application_surface.ds", 0);
    // zero noise — the channel's deinit-carrying payload doors check under
    // the ambient (the whole-file run golden sits beside)
    assert_corpus_clean("chan_surface.ds", 0);
    // zero noise — the arena items and the checked reference's field,
    // copy, equality, and deref positions check under the ambient
    assert_corpus_clean("arena_surface.ds", 0);
    // zero noise — the code-point walk's width fold beside the stored
    // byte length, the prefix and suffix marker facts, and the
    // member-keyed covered union at a direct binding and through a list
    // element check under the ambient (the whole-file run golden sits
    // beside)
    assert_corpus_clean("string_walk_report.ds", 0);
}

/// The two-file visibility package: `pub(pkg)` and `pub` names answer a
/// cross-file use site while the private name refuses per use site — the
/// pair checked together (the user file alone resolves nothing), the three
/// defining-file rejects beside the cross-file DS4017.
#[test]
fn the_visibility_pair_enforces_the_file_grain() {
    let staged = staged_corpus(&["visibility_surface.ds", "visibility_user.ds"]);
    let out = ds_check(&[
        "check",
        staged[0].to_str().expect("corpus path is UTF-8"),
        staged[1].to_str().expect("corpus path is UTF-8"),
    ]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stdout, [] as [u8; 0]);
    let stderr = String::from_utf8(out.stderr).unwrap();
    // the pair's staged rejections plus the two unknown `@std` module
    // rows the surface file spells
    assert_eq!(stderr.matches("error[").count(), 6, "{stderr}");
    assert!(stderr.contains("error[DS4017]: `hidden` is private to its defining file"));
}

/// The intended rejection prints as noise under the ambient and pins its
/// golden rendering: the overlap diagnostic the corpus header expects.
#[test]
fn the_generics_reject_item_prints_its_overlap() {
    let path = &staged_corpus(&["generics_coherent_traits.ds"])[0];
    let out = ds_check(&["check", path.to_str().expect("corpus path is UTF-8")]);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8(out.stderr).unwrap().contains(
        "error[DS2006]: instance head `int | bool` intersects the `int` instance; witness value \
         type `int`"
    ));
}

/// Without the ambient the corpus's stdlib names do not resolve: the
/// ambient is what makes the corpus check clean.
#[test]
fn without_the_ambient_the_corpus_names_stay_unresolved() {
    let path = &staged_corpus(&["types_hybrid.ds"])[0];
    let out = ds_check(&[
        "check",
        "--no-ambient",
        path.to_str().expect("corpus path is UTF-8"),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("unknown name `read_file`")
    );
}

/// A self-contained package under the ambient collides with the shared
/// namespace: tag declarations shadow across files, so the
/// duplicate class is the other families — the file's own
/// struct redefines the ambient's.
#[test]
fn a_package_redeclaring_an_ambient_name_reports_the_duplicate() {
    let out = ds_check(&["check", "tests/fixtures/ambient_redeclare.ds"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("`list` is already defined")
    );
}

/// A valid single-file package that declares every name it uses: nothing
/// to report, in either rendering.
#[test]
fn a_clean_single_file_package_is_silent() {
    for format in ["human", "json"] {
        let out = ds_check(&[
            "check",
            "--no-ambient",
            "--error-format",
            format,
            "tests/fixtures/clean.ds",
        ]);
        assert_eq!(out.status.code(), Some(0), "format {format}");
        assert_eq!(out.stdout, [] as [u8; 0], "format {format}");
        assert_eq!(out.stderr, [] as [u8; 0], "format {format}");
    }
}

/// The negative fixture: the intended overlap rejection and
/// moved-then-used pair are fatal and render golden in both formats.
#[test]
fn the_negative_fixture_renders_golden_human_diagnostics() {
    let out = ds_check(&["check", "--no-ambient", "tests/fixtures/moved_overlap.ds"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, [] as [u8; 0]);
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "\
error[DS2006]: instance head `int | bool` intersects the `int` instance; witness value type `int`
 --> tests/fixtures/moved_overlap.ds:16:14
   |
16 | impl enc for int | bool {
   |              ^^^^^^^^^^ overlapping head
   |
   = note: the earlier instance's head covers `int`; two instances of one trait must be pairwise \
         disjoint
error[DS3001]: value `c` is no longer usable
 --> tests/fixtures/moved_overlap.ds:26:8
   |
26 |   send(c)
   |        ^ used again here after move
   |
25 |   send(c)
   |        - moved here
   |
   = note: `c` is `~Copyable` and was consumed
"
    );
}

#[test]
fn the_negative_fixture_renders_golden_json_diagnostics() {
    let out = ds_check(&[
        "check",
        "--no-ambient",
        "--error-format",
        "json",
        "tests/fixtures/moved_overlap.ds",
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, [] as [u8; 0]);
    let stderr = String::from_utf8(out.stderr).unwrap();
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.len(), 2, "one JSON object per diagnostic");
    assert!(lines[0].starts_with(r#"{"code":"DS2006""#));
    assert!(lines[0].contains(r#""message":"instance head `int | bool` intersects the `int` instance; witness value type `int`""#));
    assert!(lines[0].contains(r#""primary":true"#));
    assert!(lines[1].starts_with(r#"{"code":"DS3001""#));
    assert!(lines[1].contains(r#""label":"moved here","primary":false"#));
    assert!(lines[1].contains(r#""label":"used again here after move","primary":true"#));
    assert!(lines[1].contains(r#""notes":["`c` is `~Copyable` and was consumed"]"#));
    assert!(stderr.ends_with('\n'));
}

/// A missing source refuses in the verb's own words, the path named.
#[test]
fn a_missing_source_reports_the_path() {
    let out = ds_check(&["check", "tests/fixtures/absent.ds"]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("`tests/fixtures/absent.ds` does not exist"));
}

/// A derived member's call checks clean: the resolve and check queries run
/// over the derive-expanded trees, so the synthesized impl resolves like a
/// hand-written one and the call's story is silent.
#[test]
fn a_derived_members_call_checks_clean() {
    let out = ds_check(&["check", "--no-ambient", "tests/fixtures/derive_call.ds"]);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert_eq!(stderr, "", "the derived call carries no diagnostics");
    assert_eq!(out.stdout, [] as [u8; 0]);
}

/// Two applied faces of one trait over one head declare beside each
/// other: the coherence gate keys the trait application's arguments
/// beside the self head, so the ambient json row and a user type's two
/// rows never collide. No call site dispatches them here — the member
/// solve's argument agreement stays a later slice.
#[test]
fn two_applied_faces_over_one_head_declare_beside_each_other() {
    let dir = support::guarded_dir("ds-cli-check-two-faces-");
    let path = dir.join("two_faces.ds");
    fs::write(
        &path,
        concat!(
            "enum doc_a { a_null }\n",
            "enum doc_b { b_null }\n",
            "\n",
            "impl encodes[doc_a] for int {\n",
            "  fn encode(self, doc: doc_a) -> doc_a { doc_a::a_null }\n",
            "}\n",
            "impl encodes[doc_b] for int {\n",
            "  fn encode(self, doc: doc_b) -> doc_b { doc_b::b_null }\n",
            "}\n",
        ),
    )
    .expect("the temp source writes");
    let out = ds_check(&["check", path.to_str().expect("temp path is UTF-8")]);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert_eq!(stderr, "", "the two applied faces carry no diagnostics");
    assert_eq!(out.stdout, [] as [u8; 0]);
}

/// Two applied faces of one trait over one head dispatch at their call
/// sites: each call's argument type picks the face the dispatch serves,
/// the refined record the lowering stages — the declare-beside
/// fixture's rows answering per application, the ambient json row over
/// the same head staying out of the way, the qualified spelling
/// refining the same way.
#[test]
fn two_applied_faces_dispatch_by_the_call_arguments() {
    let dir = support::guarded_dir("ds-cli-check-two-faces-dispatch-");
    let path = dir.join("two_faces_calls.ds");
    fs::write(
        &path,
        concat!(
            "enum doc_a { a_null }\n",
            "enum doc_b { b_null }\n",
            "\n",
            "impl encodes[doc_a] for int {\n",
            "  fn encode(self, doc: doc_a) -> doc_a { doc_a::a_null }\n",
            "}\n",
            "impl encodes[doc_b] for int {\n",
            "  fn encode(self, doc: doc_b) -> doc_b { doc_b::b_null }\n",
            "}\n",
            "\n",
            "fn probe(x: int, da: doc_a, db: doc_b) -> bool {\n",
            "  x.encode(da) is doc_a::a_null && x.encode(db) is doc_b::b_null\n",
            "}\n",
            "\n",
            "fn qualified(x: int, da: doc_a) -> bool {\n",
            "  encodes::encode(x, da) is doc_a::a_null\n",
            "}\n",
        ),
    )
    .expect("the temp source writes");
    let out = ds_check(&["check", path.to_str().expect("temp path is UTF-8")]);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert_eq!(
        stderr, "",
        "the argument-directed dispatches carry no diagnostics"
    );
    assert_eq!(out.stdout, [] as [u8; 0]);
}

/// A member call over a generic impl's bound variable types through the
/// bound's own trait application: `t: encodes[json]` stages the
/// application at the impl head, so the body's `self.v.encode(doc)`
/// binds `encodes`'s declared generic and answers the document. The
/// receiver is the variable itself, so no instance serves it — the
/// per-shape copies resolve the served row.
#[test]
fn a_bound_variable_dispatches_through_its_bound_application() {
    let dir = support::guarded_dir("ds-cli-check-bound-application-");
    let path = dir.join("bound.ds");
    fs::write(
        &path,
        concat!(
            "struct wrap[t] { v: t }\n",
            "\n",
            "impl[t: encodes[json]] encodes[json] for wrap[t] {\n",
            "  fn encode (self, doc: json) -> json {\n",
            "    self.v.encode(doc)\n",
            "  }\n",
            "}\n",
        ),
    )
    .expect("the temp source writes");
    let out = ds_check(&["check", path.to_str().expect("temp path is UTF-8")]);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert_eq!(stderr, "", "the bound's dispatch carries no diagnostics");
    assert_eq!(out.stdout, [] as [u8; 0]);
}

/// The @std faces resolve implicitly: `ds check` registers the session
/// composition — the run path's implicit-resolution shape — so a file
/// using the migrated json and string faces with no import row checks
/// clean exactly as `ds run` resolves it.
#[test]
fn the_std_faces_resolve_implicitly_without_an_import_row() {
    let dir = support::guarded_dir("ds-cli-check-faces-");
    let path = dir.join("faces.ds");
    fs::write(
        &path,
        concat!(
            "fn label(s: string) -> string {\n",
            "  s.trim().to_upper()\n",
            "}\n",
            "\n",
            "fn port(text: string) -> int | parse_err {\n",
            "  json_as_int(parse_json(text)?)\n",
            "}\n",
        ),
    )
    .expect("the temp source writes");
    let out = ds_check(&["check", path.to_str().expect("temp path is UTF-8")]);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert_eq!(stderr, "", "the bare face uses carry no diagnostics");
    assert_eq!(out.stdout, [] as [u8; 0]);
}

/// The linked @std shapes answer at the check: the merged composition
/// every front end serves carries them, so a bare use resolves exactly
/// as `ds run` resolves it over the implicit graph.
#[test]
fn the_std_linked_shapes_resolve_at_the_check() {
    let dir = support::guarded_dir("ds-cli-check-linked-");
    let path = dir.join("linked.ds");
    fs::write(&path, "fn probe(t: datetime) -> int {\n  1\n}\n").expect("the temp source writes");
    let out = ds_check(&["check", path.to_str().expect("temp path is UTF-8")]);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert_eq!(stderr, "", "the bare linked use resolves: {stderr}");
}

/// A local alias naming a label the ambient trait table already holds
/// refuses its own declaration (DS2005): the one-label rule keeps a
/// same-named alias from ever shadowing the ambient trait at an impl's
/// trait reference, so the alias-following resolution never faces a
/// local alias and a same-named trait at once.
#[test]
fn a_same_named_alias_over_an_ambient_trait_refuses_its_declaration() {
    let dir = support::guarded_dir("ds-cli-check-alias-shadow-");
    let path = dir.join("alias_shadow.ds");
    fs::write(
        &path,
        concat!(
            "trait marks {\n",
            "  fn mark(self) -> string\n",
            "}\n",
            "type show = marks\n",
        ),
    )
    .expect("the temp source writes");
    let out = ds_check(&["check", path.to_str().expect("temp path is UTF-8")]);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert!(
        stderr.contains("DS2005") && stderr.contains("`show` is already defined"),
        "the same-named alias refuses at its declaration: {stderr}"
    );
}

/// A file past the old 8-bit block field checks clean and runs: 257 and
/// 300 blocks each key their own typed story, so the legal source exits
/// SUCCESS instead of the former skip report gating the check.
#[test]
fn a_file_past_the_old_block_field_checks_clean_and_runs() {
    for blocks in [257_u32, 300] {
        let mut source = String::from("tag int\nfn main() -> int { 0 }\n");
        for i in 1..blocks {
            source.push_str("##\n");
            // writing into a String cannot fail
            let _ = writeln!(source, "const b{i}: int = {i}");
        }
        // The manifest stages the library reading: a bare file is the
        // script entry, whose fold would pull every top-level binding into
        // `main` and retype the diagnostics.
        let dir = support::guarded_dir("ds-cli-check-many-blocks-");
        fs::write(
            dir.join("ds.pkg"),
            "name = \"many_blocks\"\nversion = \"0.1.0\"\n",
        )
        .expect("the manifest writes");
        let path = dir.join("many_blocks.ds");
        fs::write(&path, source).expect("the temp source writes");
        let path = path.to_str().expect("temp path is UTF-8");
        let out = ds_check(&["check", "--no-ambient", path]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{blocks} blocks check clean: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.stdout, [] as [u8; 0], "{blocks} blocks");
        assert_eq!(
            out.stderr,
            [] as [u8; 0],
            "{blocks} blocks report no skip diagnostic"
        );

        let out = ds_check(&["run", "--no-ambient", "--print-result", path]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{blocks} blocks run: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.stdout, b"0\n", "{blocks} blocks run their main");
        let _ = fs::remove_dir_all(&dir);
    }
}

/// Any number of same-trait generic impls over distinct constructors
/// checks in bounded time: the coherence probe is a pure query (it once
/// grounded every candidate atom into the shared universe, and its own
/// products became later probes' candidates — five impls never returned).
#[test]
fn many_generic_impls_of_one_trait_check_clean() {
    for count in [5_u32, 50] {
        let mut source = String::from("pub trait sized { fn size(self) -> int }\n");
        for i in 0..count {
            // writing into a String cannot fail
            let _ = writeln!(source, "pub struct c{i}[t] {{ a: t }}");
        }
        for i in 0..count {
            let _ = writeln!(
                source,
                "impl[t] sized for c{i}[t] {{ fn size(self) -> int {{ 1 }} }}"
            );
        }
        source.push_str("fn main() -> int { 0 }\n");
        let dir = support::guarded_dir(&format!("ds-cli-check-coherence-{count}-"));
        let path = dir.join("many_impls.ds");
        fs::write(&path, source).expect("the temp source writes");
        let out = ds_check(&["check", path.to_str().expect("temp path is UTF-8")]);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(out.status.code(), Some(0), "count {count}");
        assert_eq!(out.stdout, [] as [u8; 0], "count {count}");
        let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
        assert_eq!(stderr, "", "count {count}");
    }
}

/// A false condition leaves the import out of the merged-ambient
/// reading too: an `@std` import's selections validate only on the
/// targets its condition holds, so the same row under a false os word
/// stays silent where the unconditional row refuses DS4019.
#[test]
fn a_false_condition_skips_the_std_selection_validation() {
    let dir = support::guarded_dir("ds-cli-check-cond-");
    let path = dir.join("cond.ds");
    fs::write(
        &path,
        concat!(
            "import @std/nope (x) if os == \"nostros\"\n",
            "\n",
            "fn main() -> int {\n",
            "  7\n",
            "}\n",
        ),
    )
    .expect("the temp source writes");
    let out = ds_check(&["check", path.to_str().expect("temp path is UTF-8")]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the excluded import validates nothing"
    );
    let held = dir.join("held.ds");
    fs::write(
        &held,
        "import @std/nope (x)\n\nfn main() -> int {\n  7\n}\n",
    )
    .expect("the temp source writes");
    let out = ds_check(&["check", held.to_str().expect("temp path is UTF-8")]);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    assert!(
        stderr.contains("DS4019"),
        "the held selection validates: {stderr}"
    );
}

/// A user type and a same-label case answer the same clean check in
/// either declaration order: the struct mint goes per-declaration and
/// the case's def lives in the case namespace, so swapping the two
/// declaring files' positions in the `ds check` command keeps every
/// reading — the struct's own brace construction, the qualified case
/// path, and the bare label's arm — unchanged.
#[test]
fn a_user_type_and_a_case_keep_either_declaration_order() {
    let user_type = concat!(
        "pub struct not_found { path: string }\n",
        "pub fn mk_s() -> not_found {\n",
        "  not_found { path: \"s\" }\n",
        "}\n",
    );
    let cases = concat!(
        "pub enum perr { not_found { path: string }, halt }\n",
        "pub fn mk_e() -> perr {\n",
        "  perr::not_found(path: \"e\")\n",
        "}\n",
    );
    let entry = concat!(
        "fn main() -> () {\n",
        "  const s = mk_s()\n",
        "  println(s.path)\n",
        "  const e = mk_e()\n",
        "  match e {\n",
        "    perr::not_found { path } => println(\"case ${path}\")\n",
        "    perr::halt => println(\"halt\")\n",
        "  }\n",
        "  const t = not_found { path: \"bare-in-entry\" }\n",
        "  println(t.path)\n",
        "}\n",
    );
    for (first, second) in [(user_type, cases), (cases, user_type)] {
        let dir = support::guarded_dir("ds-cli-check-order-");
        let a = dir.join("a.ds");
        let b = dir.join("b.ds");
        let entry_path = dir.join("z.ds");
        fs::write(&a, first).expect("the temp source writes");
        fs::write(&b, second).expect("the temp source writes");
        fs::write(&entry_path, entry).expect("the temp source writes");
        let out = ds_check(&[
            "check",
            a.to_str().expect("temp path is UTF-8"),
            b.to_str().expect("temp path is UTF-8"),
            entry_path.to_str().expect("temp path is UTF-8"),
        ]);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(out.status.code(), Some(0), "either declaration order");
        assert_eq!(out.stdout, [] as [u8; 0], "either declaration order");
        let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
        assert_eq!(stderr, "", "the declaration order changes nothing");
    }
}

/// One temp source checked under the ambient, answering (exit code, stderr).
fn ambient_check(prefix: &str, source: &str) -> (i32, String) {
    let dir = support::guarded_dir(prefix);
    let path = dir.join("probe.ds");
    fs::write(&path, source).expect("the temp source writes");
    let out = ds_check(&["check", path.to_str().expect("temp path is UTF-8")]);
    let stderr = String::from_utf8(out.stderr).expect("utf-8 stderr");
    (out.status.code().unwrap_or(-1), stderr)
}

/// The corpus-found match gap over the ambient's own multi-case enums:
/// a head arm subtracts its case set from the catchall binder (the
/// io-union programs' natural spelling, with the diverging sibling
/// leaving the binder the list alone) — while the honest refusals
/// stay: a head naming no scrutinee member refuses beside the
/// catchall's whole-union use, and the never-typed binder keeps its
/// genuinely ambiguous call.
#[test]
fn enum_head_arms_narrow_the_catchall_under_the_ambient() {
    // the multi-case head arm refines the catchall binder
    let (code, stderr) = ambient_check(
        "ds-cli-check-head-arm-",
        concat!(
            "fn f(r: list[string] | io_err) -> int {\n",
            "  match r {\n",
            "    io_err => 0,\n",
            "    xs => xs.len(),\n",
            "  }\n",
            "}\n",
        ),
    );
    assert_eq!(code, 0, "the head arm narrows the catchall: {stderr}");
    assert_eq!(stderr, "");
    // the diverging sibling arm leaves the binder the list alone
    let (code, stderr) = ambient_check(
        "ds-cli-check-head-arm-",
        concat!(
            "fn f(r: list[string] | io_err) -> int {\n",
            "  match r {\n",
            "    io_err => panic(\"io\"),\n",
            "    xs => {\n",
            "      var n = 0\n",
            "      for name in xs { n = n + 1 }\n",
            "      n\n",
            "    },\n",
            "  }\n",
            "}\n",
        ),
    );
    assert_eq!(
        code, 0,
        "the diverging sibling narrows the binder: {stderr}"
    );
    assert_eq!(stderr, "");
    // a head naming no scrutinee member refuses; the catchall then
    // keeps the whole union, so its ambiguous call refuses beside it
    let (code, stderr) = ambient_check(
        "ds-cli-check-head-refusal-",
        concat!(
            "fn f(r: string | list[int]) -> int {\n",
            "  match r {\n",
            "    io_err => 0,\n",
            "    xs => xs.len(),\n",
            "  }\n",
            "}\n",
        ),
    );
    assert_eq!(code, 1);
    assert!(
        stderr.contains("DS2045") && stderr.contains("a bare `io_err` names no member of"),
        "the non-member head refuses: {stderr}"
    );
    assert!(
        stderr.contains("DS2013") && stderr.contains("no method `len` accepts receiver"),
        "the unrefined catchall call refuses: {stderr}"
    );
    // the never-typed scrutinee keeps the genuinely ambiguous catchall:
    // no arm head names a member, so the binder holds the whole
    // (uninhabited) scrutinee and every len owner accepts it
    let (code, stderr) = ambient_check(
        "ds-cli-check-head-refusal-",
        concat!(
            "fn f(r: never) -> int {\n",
            "  match r {\n",
            "    io_err => 0,\n",
            "    xs => xs.len(),\n",
            "  }\n",
            "}\n",
        ),
    );
    assert_eq!(code, 1);
    assert!(
        stderr.contains("DS2045") && stderr.contains("a bare `io_err` names no member of `never`"),
        "the head names no never member: {stderr}"
    );
    assert!(
        stderr.contains("DS2014") && stderr.contains("truly ambiguous"),
        "the never-typed binder's call stays ambiguous: {stderr}"
    );
}

/// The corpus-found bool match gap: both literals tested by unguarded
/// arms exhaust the atom, while one literal alone keeps the honest
/// missing-`bool` refusal.
#[test]
fn literal_bool_arms_exhaust_under_the_ambient() {
    // both bool literals exhaust the atom
    let (code, stderr) = ambient_check(
        "ds-cli-check-bool-match-",
        concat!(
            "fn f(ok: bool) -> string {\n",
            "  match ok {\n",
            "    true => \"yes\",\n",
            "    false => \"no\",\n",
            "  }\n",
            "}\n",
        ),
    );
    assert_eq!(code, 0, "the literal pair exhausts bool: {stderr}");
    assert_eq!(stderr, "");
    // one literal alone keeps the missing-`bool` refusal
    let (code, stderr) = ambient_check(
        "ds-cli-check-bool-match-",
        concat!(
            "fn f(ok: bool) -> string {\n",
            "  match ok {\n",
            "    true => \"yes\",\n",
            "  }\n",
            "}\n",
        ),
    );
    assert_eq!(code, 1);
    assert!(
        stderr.contains("DS2003")
            && stderr.contains("match on `bool` is not exhaustive: missing: `bool`"),
        "the one-literal match stays refused: {stderr}"
    );
}

/// The reserved-label flood's regression pin: a payloaded case named
/// `none` refuses once, at the case's own line, and the ambient stays
/// clean. The declaration used to pass and poison the whole package —
/// the def claimed the case namespace's `none` entry, every sentinel
/// flipped, and the ambient's own `t | none` unions stopped solving,
/// flooding the report with over a hundred diagnostics pointing into
/// the ambient's files. The probe's head deliberately shares the json
/// encode arm's binder name `e`: the head-arm override used to drag
/// the private enum's case set into that arm (DS4017/DS2002 pointing
/// at the ambient's own `e => { e }`), so the colliding name keeps the
/// isolation this pin claims exercised.
#[test]
fn a_payloaded_none_case_refuses_at_the_user_line_only() {
    let (code, stderr) = ambient_check("ds-cli-check-none-payload-", "enum e { none(int) }\n");
    assert_eq!(code, 1, "{stderr}");
    assert_eq!(
        stderr.matches("error[").count(),
        1,
        "the refusal stands alone: {stderr}"
    );
    assert!(stderr.contains("DS2022"), "{stderr}");
    assert!(
        stderr.contains("probe.ds"),
        "the excerpt points at the user's line: {stderr}"
    );
    assert!(
        !stderr.contains("ambient.ds"),
        "the ambient stays out of the report: {stderr}"
    );
}

/// The head-name namespace stays user-file-private: a private generic
/// head sharing the json encode arm's binder name used to override the
/// ambient's arm label through the shared namespace (DS4017 at the
/// label, DS2045 at the arm, DS4017/DS2002 at the arm body); the
/// override now resolves only through defs the match's own file can
/// reach, so the arm keeps its binder reading and both files check.
#[test]
fn a_private_head_name_never_overrides_another_files_arm_binder() {
    let (code, stderr) = ambient_check("ds-cli-check-head-privacy-", "enum e[T] { some(T) }\n");
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stderr, "", "the ambient stays clean: {stderr}");
}

/// The tag-side reserved-label flood's regression pin: a tag spelling
/// `none` refuses once, at the tag's own line, and the ambient stays
/// clean. A tag claims its label in the type namespace whatever its
/// payload — the bare face included, unlike a bare enum case, which
/// restates its own enum's unit atom — so every face used to flip the
/// ambient's `none` sentinels, and the ambient's own `t | none` unions
/// answered the private tag instead, flooding the report with dozens of
/// diagnostics pointing into the ambient's files (59 bare, 176 brace,
/// 177 tuple). All three faces pin the same isolation.
#[test]
fn a_none_tag_refuses_at_the_user_line_only() {
    for (label, source) in [
        ("bare", "tag none\n"),
        ("named payload", "tag none { x: int }\n"),
        ("tuple payload", "tag none(int)\n"),
    ] {
        let (code, stderr) = ambient_check("ds-cli-check-none-tag-", source);
        assert_eq!(code, 1, "{label}: {stderr}");
        assert_eq!(
            stderr.matches("error[").count(),
            1,
            "{label}: the refusal stands alone: {stderr}"
        );
        assert!(stderr.contains("DS2022"), "{label}: {stderr}");
        assert!(
            stderr.contains("probe.ds"),
            "{label}: the excerpt points at the user's line: {stderr}"
        );
        assert!(
            !stderr.contains("ambient.ds"),
            "{label}: the ambient stays out of the report: {stderr}"
        );
    }
}

/// The head-side reserved-label flood's regression pin: a declaration
/// head spelling `none` — struct, enum, type alias, fn, extern fn, or
/// trait — refuses once, at the head's own line, and the ambient stays
/// clean. A head claims its label in the type or the value namespace,
/// and the claim alone flips the package-wide "declares `none`" bit the
/// checker's every sentinel reading guards on, so each face used to
/// flood the report with dozens of diagnostics pointing into the
/// ambient's files (105 struct, 105 enum, 107 alias, 124 fn, 182
/// trait). All six faces pin the same isolation.
#[test]
fn a_none_declaration_head_refuses_at_the_user_line_only() {
    for (label, source) in [
        ("struct", "struct none { x: int }\n"),
        ("enum", "enum none { a }\n"),
        ("type alias", "type none = int\n"),
        ("fn", "fn none() -> int { 7 }\n"),
        ("extern fn", "extern fn none() -> int\n"),
        ("trait", "trait none { }\n"),
    ] {
        let (code, stderr) = ambient_check("ds-cli-check-none-head-", source);
        assert_eq!(code, 1, "{label}: {stderr}");
        assert_eq!(
            stderr.matches("error[").count(),
            1,
            "{label}: the refusal stands alone: {stderr}"
        );
        assert!(stderr.contains("DS2022"), "{label}: {stderr}");
        assert!(
            stderr.contains("probe.ds"),
            "{label}: the excerpt points at the user's line: {stderr}"
        );
        assert!(
            !stderr.contains("ambient.ds"),
            "{label}: the ambient stays out of the report: {stderr}"
        );
    }
}

/// The case-side reserved-label flood's regression pin: a bare `none`
/// enum case is transparent in its own file and claims no other file's
/// universe spelling. The case's def used to hand every other file's
/// `none` readings a private-use refusal — under the ambient the report
/// carried DS4017 into std/ambient.ds on every `t | none` row, `none`
/// value, and `is none` test, each naming the user's case def as the
/// private definition. The reserved atom's sentinel reads now answer
/// per file, so the ambient keeps its universe reading beside the
/// claim and the declaring file keeps its own case.
#[test]
fn a_bare_none_case_keeps_the_ambient_clean() {
    // the declaring file's own face: the case stays transparent under
    // the ambient too
    let (code, stderr) = ambient_check(
        "ds-cli-check-none-case-",
        concat!(
            "enum opt {\n",
            "  some(int)\n",
            "  none\n",
            "}\n",
            "fn f(x: int?) -> int | none { x }\n",
            "fn mk(o: opt) -> int {\n",
            "  match o {\n",
            "    some(n) => n,\n",
            "    none => 0,\n",
            "  }\n",
            "}\n",
        ),
    );
    assert_eq!(
        code, 0,
        "the bare case stays transparent per file: {stderr}"
    );
    assert!(
        !stderr.contains("ambient.ds"),
        "the ambient stays out of the report: {stderr}"
    );
    // the flood's exact face: the claim alone, no use of its own
    let (code, stderr) = ambient_check("ds-cli-check-none-case-", "enum e2 { none }\n");
    assert_eq!(
        code, 0,
        "the ambient checks clean beside the claim: {stderr}"
    );
}

/// The duplicate-claim flood's regression pin: a user declaration
/// claiming a name the ambient already declared — a tag or struct over
/// the `io_err` enum, a struct over the generic `list`, a struct over
/// the `json` enum, a struct or alias over the reserved `str`
/// conversion — refuses once, at the claim's own line, with the
/// existing duplicate-class refusal. The claim used to reach the
/// checker's declaration passes and mint its atom and shape under the
/// ambient's own def, so the ambient's own sites refused against the
/// duplicate's shape — 130 diagnostics for `struct list`, 42 for
/// `struct json`, 13 for the `str` family, 3 for the `io_err` family —
/// with the real offense buried among them. Each face now pins the
/// single DS2005; the ambient's declaration appears only as the
/// refusal's first-defined evidence, never as a diagnostic of its own.
#[test]
fn a_duplicate_claim_against_the_ambient_refuses_at_the_user_line_only() {
    for (label, source) in [
        ("tag over the io enum", "tag io_err\n"),
        ("struct over the io enum", "struct io_err { x: int }\n"),
        ("struct over the generic list", "struct list { x: int }\n"),
        ("struct over the json enum", "struct json { x: int }\n"),
        ("struct over the str conversion", "struct str { x: int }\n"),
        ("alias over the str conversion", "type str = int\n"),
    ] {
        let (code, stderr) = ambient_check("ds-cli-check-dup-claim-", source);
        assert_eq!(code, 1, "{label}: {stderr}");
        assert_eq!(
            stderr.matches("error[").count(),
            1,
            "{label}: the refusal stands alone: {stderr}"
        );
        assert!(stderr.contains("DS2005"), "{label}: {stderr}");
        assert!(
            stderr.contains("probe.ds"),
            "{label}: the excerpt points at the user's line: {stderr}"
        );
        assert_eq!(
            stderr.matches("ambient.ds").count(),
            1,
            "{label}: the ambient rides only the first-defined evidence: {stderr}"
        );
    }
}

/// The call-formed-value claim's regression pin: a user type-namespace
/// claim over an ordinary ambient fn the ambient's own text call-forms
/// — `struct panic` over the abort the assert family spells five times
/// — used to register cleanly (the name coexists across namespaces by
/// design) and flood DS2014 at every call form the ambient's own
/// bodies spell, the primary spans inside the ambient's file while the
/// claim rode free. The inventory gate refuses the claim at its own
/// line instead: one DS2005, the ambient's declaration riding only the
/// first-defined evidence, the ambient's call forms reading the value
/// alone. A call form beside the claim (the user's own) stays refused
/// the same way — the claim refuses, the call form reads the value.
/// The contrast faces stay clean: the ambient declares `println` and
/// `fields` but never call-forms them in its own bodies, so their
/// claims keep the coexistence.
#[test]
fn a_claim_over_an_ambient_call_formed_value_refuses_at_the_claim() {
    // the flood's exact face: exactly one diagnostic, at the user's span
    let (code, stderr) = ambient_check("ds-cli-check-call-formed-", "struct panic { x: int }\n");
    assert_eq!(code, 1, "{stderr}");
    assert_eq!(
        stderr.matches("error[").count(),
        1,
        "the refusal stands alone: {stderr}"
    );
    assert!(stderr.contains("DS2005"), "{stderr}");
    assert!(
        !stderr.contains("DS2014"),
        "no call-form ambiguity rides the refusal: {stderr}"
    );
    assert!(
        stderr.contains("probe.ds"),
        "the refusal stands at the user's line: {stderr}"
    );
    assert_eq!(
        stderr.matches("ambient.ds").count(),
        1,
        "the ambient rides only the first-defined evidence: {stderr}"
    );
    // the claim beside its own call form: the claim refuses, the call
    // form reads the value alone — the flood family collapses to the one
    // refusal
    let (code, stderr) = ambient_check(
        "ds-cli-check-call-formed-",
        "struct panic { x: int }\nfn fire() { panic(\"x\") }\n",
    );
    assert_eq!(code, 1, "{stderr}");
    assert_eq!(
        stderr.matches("error[").count(),
        1,
        "the refusal stands alone beside the call form: {stderr}"
    );
    assert!(stderr.contains("DS2005"), "{stderr}");
    assert!(!stderr.contains("DS2014"), "{stderr}");
    // the contrast faces: declared but never call-formed claims clean
    for (label, source) in [
        ("struct over println", "struct println { x: int }\n"),
        ("struct over fields", "struct fields { x: int }\n"),
    ] {
        let (code, stderr) = ambient_check("ds-cli-check-call-formed-", source);
        assert_eq!(code, 0, "{label}: {stderr}");
        assert_eq!(
            stderr, "",
            "{label}: the contrast face stays clean: {stderr}"
        );
    }
}

/// The bare-binder arm's misspelling hint end to end: a near-miss label
/// warns (DS2066) without failing the check, naming the case and its
/// spelling, and the used catch-all keeps the check's stderr empty.
#[test]
fn a_near_miss_binder_warns_without_failing_the_check() {
    let (code, stderr) = ambient_check(
        "ds-cli-check-near-miss-",
        concat!(
            "enum color { red, green, blue }\n",
            "fn pick(c: color) -> string {\n",
            "  match c {\n",
            "    red => \"r\"\n",
            "    gren => \"g\"\n",
            "  }\n",
            "}\n",
        ),
    );
    assert_eq!(code, 0, "a warning is no refusal: {stderr}");
    assert!(
        stderr.contains("warning[DS2066]") && stderr.contains("did you mean the case `green`"),
        "the near-miss warns with the case's spelling: {stderr}"
    );
    let (code, stderr) = ambient_check(
        "ds-cli-check-near-miss-used-",
        concat!(
            "enum color { red, green, blue }\n",
            "fn pick(c: color) -> color {\n",
            "  match c {\n",
            "    red => red\n",
            "    rest => rest\n",
            "  }\n",
            "}\n",
        ),
    );
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stderr, "", "the used catch-all stays silent: {stderr}");
}
