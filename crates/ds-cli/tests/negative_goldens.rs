//! The golden negative suite: every diagnostic class the checker
//! rejects, driven through `ds check` on one minimal fixture per class,
//! pinned byte-identical in both renderings. A renderer or message
//! change is a one-line golden diff, never a silent drift.
//!
//! Coverage: DS2001 is exempt (ordering noise confined to the
//! get_port tension); DS3002 has no triggering surface (every binding
//! form carries an initializer, so the uninitialized state never
//! reaches a use; a unit test inside the affine pass pins the lattice
//! base instead). DS2012 is pinned on both of its surface routes: the
//! tuple expression and the tuple type annotation. DS2008 is pinned on
//! pinned on three routes (the tail `?`'s escape refusal, the inverted
//! split whose failure the return union cannot carry, reported at the
//! operator, and the unit-return body whose failure has nowhere to
//! propagate at all). DS2045 is pinned on
//! both of its routes (the bare and qualified spellings of an unknown
//! member); DS2014's fn-versus-tag route is the constructor collision
//! the fixture narrows to, and its second route is the call-form
//! collision between the type and value namespaces. Also pinned here:
//! DS1013 (a lambda named at the top level), DS2015 (`self` as a type
//! name), DS2016 (the annotated receiver), DS1014 (a top-level statement
//! outside the entry file), DS3006 (a `const` binding fed to a `mut`
//! window parameter; the place-store route rooted at a `const` binding
//! rejects by the mut window's own spelling gate; a `mut self` trait
//! member on a `const` receiver), DS3005 (a `~Copyable` borrow returning
//! out of its call), DS2018 (an impl member diverging from its trait
//! member's registered signature), DS2019 (an impl member re-declaring a
//! defaulted parameter, whose single authority is the trait
//! declaration), and DS2006's three routes: the generic-head instantiation
//! probe, the inferred return, and the package-level ordering-hidden
//! generic pair whose bounds only a later impl intersects (reported by
//! the closure pass over the closed instance set). DS2002's lambda-frame
//! route is pinned too: a break lexically inside a lambda within a loop
//! reports the crossed frame boundary at check time. DS1015, the
//! script-mode collision with a written `main`, fires only through
//! `parse_script` and is pinned in ds-parse's unit suite instead.
//! DS1019 (two comparison operators over one operand list) joins the
//! parse-side pins, and DS2022 pins the reserved-label gate: a payloaded
//! case named `none` refuses at the case's own declaration span, and a
//! tag of any face spelling the label refuses at the tag's own span
//! (pinned in check.rs, the tag faces sharing the class's one fixture). DS2056/DS2057/DS2058 pin
//! the checked reference's three refusal classes: a write through a `deref` place (assignment,
//! store, `mut`-receiving member call), a reference crossing a fiber
//! boundary (spawn capture, channel payload, fork-join answer, nursery
//! failure payload), and a `ref[t]` over a `~Copyable` element.

use std::{
    env, fs,
    process::{Command, Output},
};

/// One pinned case: the fixture stem and its two goldens.
struct Case {
    stem: &'static str,
    human: &'static str,
    json: &'static str,
}

/// The golden directory, relative to this crate's manifest (the tests'
/// working directory).
const GOLDENS: &str = "tests/goldens";
/// The negative fixtures, relative to this crate's manifest.
const FIXTURES: &str = "tests/fixtures/negative";

const CASES: &[Case] = &[
    Case {
        stem: "ds1008_unclosed_delimiter",
        human: include_str!("goldens/ds1008_unclosed_delimiter.human"),
        json: include_str!("goldens/ds1008_unclosed_delimiter.json"),
    },
    Case {
        stem: "ds1013_named_const_lambda",
        human: include_str!("goldens/ds1013_named_const_lambda.human"),
        json: include_str!("goldens/ds1013_named_const_lambda.json"),
    },
    Case {
        // The manifest beside this one fixture keeps the library reading
        // the code pins (a top-level statement outside the entry file);
        // the bare flat fixtures stay bare, their own runs the scripts.
        stem: "entry/ds1014_top_level_statement",
        human: include_str!("goldens/entry/ds1014_top_level_statement.human"),
        json: include_str!("goldens/entry/ds1014_top_level_statement.json"),
    },
    Case {
        stem: "ds1019_comparison_chain",
        human: include_str!("goldens/ds1019_comparison_chain.human"),
        json: include_str!("goldens/ds1019_comparison_chain.json"),
    },
    Case {
        stem: "ds2002_loop_exit_in_lambda",
        human: include_str!("goldens/ds2002_loop_exit_in_lambda.human"),
        json: include_str!("goldens/ds2002_loop_exit_in_lambda.json"),
    },
    Case {
        stem: "ds2002_not_iterable",
        human: include_str!("goldens/ds2002_not_iterable.human"),
        json: include_str!("goldens/ds2002_not_iterable.json"),
    },
    Case {
        stem: "ds2003_non_exhaustive_match",
        human: include_str!("goldens/ds2003_non_exhaustive_match.human"),
        json: include_str!("goldens/ds2003_non_exhaustive_match.json"),
    },
    Case {
        // The match spans more lines than ds-diag's excerpt cap, so its
        // label renders head and tail lines around the skipped-count
        // marker, the gutter two cells wide over a two-digit line.
        stem: "ds2003_excerpt_cap_match",
        human: include_str!("goldens/ds2003_excerpt_cap_match.human"),
        json: include_str!("goldens/ds2003_excerpt_cap_match.json"),
    },
    Case {
        stem: "ds2004_unresolved_dot_callee",
        human: include_str!("goldens/ds2004_unresolved_dot_callee.human"),
        json: include_str!("goldens/ds2004_unresolved_dot_callee.json"),
    },
    Case {
        // The duplicate-definition shape pin: the refused redefinition
        // leads as the labeled primary (the header's own excerpt), the
        // earlier definition follows as the labeled secondary.
        stem: "ds2005_duplicate_definition",
        human: include_str!("goldens/ds2005_duplicate_definition.human"),
        json: include_str!("goldens/ds2005_duplicate_definition.json"),
    },
    Case {
        // The fixture sits beside the entry/ manifest: a member reading,
        // so the plain top-level `const` stays a declaration the script
        // fold would otherwise turn into a local. The refusal is the
        // checker's own: the boundary and the remedy in one diagnostic,
        // the lowerer's DS4009 backstop never reached.
        stem: "entry/ds2067_top_level_value_read",
        human: include_str!("goldens/entry/ds2067_top_level_value_read.human"),
        json: include_str!("goldens/entry/ds2067_top_level_value_read.json"),
    },
    Case {
        stem: "ds2006_instance_overlap",
        human: include_str!("goldens/ds2006_instance_overlap.human"),
        json: include_str!("goldens/ds2006_instance_overlap.json"),
    },
    Case {
        stem: "ds2006_generic_head_overlap",
        human: include_str!("goldens/ds2006_generic_head_overlap.human"),
        json: include_str!("goldens/ds2006_generic_head_overlap.json"),
    },
    Case {
        stem: "ds2006_late_bound_pair",
        human: include_str!("goldens/ds2006_late_bound_pair.human"),
        json: include_str!("goldens/ds2006_late_bound_pair.json"),
    },
    Case {
        stem: "ds2008_propagation_containment",
        human: include_str!("goldens/ds2008_propagation_containment.human"),
        json: include_str!("goldens/ds2008_propagation_containment.json"),
    },
    Case {
        stem: "ds2008_failure_left_in_value",
        human: include_str!("goldens/ds2008_failure_left_in_value.human"),
        json: include_str!("goldens/ds2008_failure_left_in_value.json"),
    },
    Case {
        stem: "ds2008_unit_return_swallow",
        human: include_str!("goldens/ds2008_unit_return_swallow.human"),
        json: include_str!("goldens/ds2008_unit_return_swallow.json"),
    },
    Case {
        stem: "ds2012_tuple_distribution_cap",
        human: include_str!("goldens/ds2012_tuple_distribution_cap.human"),
        json: include_str!("goldens/ds2012_tuple_distribution_cap.json"),
    },
    Case {
        stem: "ds2013_unsatisfied_constraint",
        human: include_str!("goldens/ds2013_unsatisfied_constraint.human"),
        json: include_str!("goldens/ds2013_unsatisfied_constraint.json"),
    },
    Case {
        // The derived show's missing-part diagnostic presents at each
        // part's own span — the field name's first byte — never at the
        // attribute: the synthesized dispatch carries the part's
        // written extent.
        stem: "ds2013_derive_part_span",
        human: include_str!("goldens/ds2013_derive_part_span.human"),
        json: include_str!("goldens/ds2013_derive_part_span.json"),
    },
    Case {
        stem: "ds2014_ambiguous_call",
        human: include_str!("goldens/ds2014_ambiguous_call.human"),
        json: include_str!("goldens/ds2014_ambiguous_call.json"),
    },
    Case {
        stem: "ds2014_namespace_call_collision",
        human: include_str!("goldens/ds2014_namespace_call_collision.human"),
        json: include_str!("goldens/ds2014_namespace_call_collision.json"),
    },
    Case {
        stem: "ds2045_unknown_tag_member",
        human: include_str!("goldens/ds2045_unknown_tag_member.human"),
        json: include_str!("goldens/ds2045_unknown_tag_member.json"),
    },
    Case {
        stem: "ds2050_selection_without_dispatch",
        human: include_str!("goldens/ds2050_selection_without_dispatch.human"),
        json: include_str!("goldens/ds2050_selection_without_dispatch.json"),
    },
    Case {
        stem: "ds2051_unknown_instance_selection",
        human: include_str!("goldens/ds2051_unknown_instance_selection.human"),
        json: include_str!("goldens/ds2051_unknown_instance_selection.json"),
    },
    Case {
        stem: "ds2015_lowercase_self_type",
        human: include_str!("goldens/ds2015_lowercase_self_type.human"),
        json: include_str!("goldens/ds2015_lowercase_self_type.json"),
    },
    Case {
        stem: "ds2016_annotated_receiver",
        human: include_str!("goldens/ds2016_annotated_receiver.human"),
        json: include_str!("goldens/ds2016_annotated_receiver.json"),
    },
    Case {
        stem: "ds2018_impl_member_signature",
        human: include_str!("goldens/ds2018_impl_member_signature.human"),
        json: include_str!("goldens/ds2018_impl_member_signature.json"),
    },
    Case {
        stem: "ds2019_impl_member_default",
        human: include_str!("goldens/ds2019_impl_member_default.human"),
        json: include_str!("goldens/ds2019_impl_member_default.json"),
    },
    Case {
        // The reserved-label gate's own fixture: the declaration refuses
        // at the case's span, checked without the ambient (the ambient's
        // single namespace would layer unrelated collisions under it).
        stem: "ds2022_none_payload_case",
        human: include_str!("goldens/ds2022_none_payload_case.human"),
        json: include_str!("goldens/ds2022_none_payload_case.json"),
    },
    Case {
        stem: "ds2018_inferred_impl_return",
        human: include_str!("goldens/ds2018_inferred_impl_return.human"),
        json: include_str!("goldens/ds2018_inferred_impl_return.json"),
    },
    Case {
        stem: "ds2056_reference_write",
        human: include_str!("goldens/ds2056_reference_write.human"),
        json: include_str!("goldens/ds2056_reference_write.json"),
    },
    Case {
        stem: "ds2057_reference_across_fiber",
        human: include_str!("goldens/ds2057_reference_across_fiber.human"),
        json: include_str!("goldens/ds2057_reference_across_fiber.json"),
    },
    Case {
        stem: "ds2057_cell_across_fiber",
        human: include_str!("goldens/ds2057_cell_across_fiber.human"),
        json: include_str!("goldens/ds2057_cell_across_fiber.json"),
    },
    Case {
        stem: "ds2058_reference_uncarriable",
        human: include_str!("goldens/ds2058_reference_uncarriable.human"),
        json: include_str!("goldens/ds2058_reference_uncarriable.json"),
    },
    Case {
        stem: "ds3001_moved_then_used",
        human: include_str!("goldens/ds3001_moved_then_used.human"),
        json: include_str!("goldens/ds3001_moved_then_used.json"),
    },
    Case {
        stem: "ds3006_mut_window_const_receiver",
        human: include_str!("goldens/ds3006_mut_window_const_receiver.human"),
        json: include_str!("goldens/ds3006_mut_window_const_receiver.json"),
    },
    Case {
        stem: "ds3006_member_call_const_receiver",
        human: include_str!("goldens/ds3006_member_call_const_receiver.human"),
        json: include_str!("goldens/ds3006_member_call_const_receiver.json"),
    },
    Case {
        stem: "ds3006_place_store_const_receiver",
        human: include_str!("goldens/ds3006_place_store_const_receiver.human"),
        json: include_str!("goldens/ds3006_place_store_const_receiver.json"),
    },
    Case {
        stem: "ds3005_borrow_escapes",
        human: include_str!("goldens/ds3005_borrow_escapes.human"),
        json: include_str!("goldens/ds3005_borrow_escapes.json"),
    },
    Case {
        stem: "ds3004_deinit_shape",
        human: include_str!("goldens/ds3004_deinit_shape.human"),
        json: include_str!("goldens/ds3004_deinit_shape.json"),
    },
];

/// The fixtures are self-contained negative packages: checked without the
/// stdlib ambient, whose single namespace would layer unrelated DS2005
/// collisions under each pinned code.
fn ds_check(case: &Case, format: &str) -> Output {
    let fixture = format!("{FIXTURES}/{}.ds", case.stem);
    Command::new(env!("CARGO_BIN_EXE_ds"))
        .args(["check", "--no-ambient", "--error-format", format, &fixture])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("the ds binary builds with the test")
}

/// Every fixture is a plain file (no `// items:` header), so its
/// diagnostics are all fatal: exit 1, nothing on stdout, and the human
/// rendering byte-identical to the golden.
#[test]
fn human_rendering_matches_the_golden() {
    for case in CASES {
        let out = ds_check(case, "human");
        assert_eq!(out.status.code(), Some(1), "{}: exit", case.stem);
        assert_eq!(out.stdout, [] as [u8; 0], "{}: stdout", case.stem);
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            case.human,
            "{}: human rendering",
            case.stem
        );
    }
}

/// The JSONL rendering: one object per diagnostic, byte-identical to the
/// golden, so a schema or field-order change is a diff here.
#[test]
fn json_rendering_matches_the_golden() {
    for case in CASES {
        let out = ds_check(case, "json");
        assert_eq!(out.status.code(), Some(1), "{}: exit", case.stem);
        assert_eq!(out.stdout, [] as [u8; 0], "{}: stdout", case.stem);
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            case.json,
            "{}: json rendering",
            case.stem
        );
    }
}

/// Fixture/golden parity: every `.ds` file under the negative fixtures
/// has a case with both goldens, and every golden file belongs to a
/// case, so a fixture without a golden fails here instead of passing
/// silently.
#[test]
fn every_fixture_and_golden_belongs_to_a_case() {
    // One scan per root, the root's own files flat and one directory
    // level below it spelled `dir/stem` (the entry fixture's manifest
    // makes its directory the package shape the code pins).
    let mut fixtures = scan_stems(&format!("{}/{FIXTURES}", env!("CARGO_MANIFEST_DIR")), &[
        "ds",
    ]);
    fixtures.sort();

    let mut goldens = scan_stems(&format!("{}/{GOLDENS}", env!("CARGO_MANIFEST_DIR")), &[
        "human", "json",
    ]);
    goldens.sort();
    goldens.dedup();

    let mut cases: Vec<&str> = CASES.iter().map(|c| c.stem).collect();
    cases.sort_unstable();

    assert_eq!(
        fixtures.iter().map(String::as_str).collect::<Vec<_>>(),
        cases,
        "every fixture has a case"
    );
    assert_eq!(
        goldens.iter().map(String::as_str).collect::<Vec<_>>(),
        cases,
        "every golden belongs to a case"
    );
}

/// The stems of one root's pinned files: the root's own `*.ds` (or
/// golden-extension) files answer their file stem, and one level of
/// subdirectories answers `dir/stem`, the spelling the case list uses.
fn scan_stems(root: &str, extensions: &[&str]) -> Vec<String> {
    let mut stems = Vec::new();
    for entry in fs::read_dir(root).expect("the scanned directory exists") {
        let path = entry.expect("directory entry reads").path();
        if path.is_dir() {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            stems.extend(
                scan_stems(&path.to_string_lossy(), extensions)
                    .into_iter()
                    .map(|stem| format!("{name}/{stem}")),
            );
        } else if path
            .extension()
            .is_some_and(|ext| extensions.contains(&ext.to_string_lossy().as_ref()))
        {
            stems.push(path.file_stem().unwrap().to_string_lossy().into_owned());
        }
    }
    stems
}

/// Drift guard: the diagnostic code a golden pins appears in its
/// fixture's file name, so the suite's organization is checkable from
/// the goldens themselves. Every diagnostic in a multi-diagnostic
/// golden must carry the file-name code.
#[test]
fn every_golden_code_names_its_fixture() {
    for case in CASES {
        let prefix = case
            .stem
            .rsplit('/')
            .next()
            .unwrap_or("")
            .split('_')
            .next()
            .unwrap_or("");
        for line in case.human.lines().filter(|l| l.starts_with("error[")) {
            let code = line
                .strip_prefix("error[")
                .and_then(|rest| rest.split(']').next())
                .unwrap_or_default()
                .to_ascii_lowercase();
            assert_eq!(code, prefix, "{}: human code {}", case.stem, line);
        }
        for line in case.json.lines() {
            let code = line
                .split_once(r#""code":""#)
                .and_then(|(_, rest)| rest.split('"').next())
                .unwrap_or_default()
                .to_ascii_lowercase();
            assert_eq!(code, prefix, "{}: json code", case.stem);
        }
    }
}
