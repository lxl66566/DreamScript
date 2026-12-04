//! The slow-bound overrides in `.config/nextest.toml` select tests by name, so a
//! retitled test drops its bound back to the profile default with nothing red:
//! the bind roster carried `a_moved_handle_parameter_refuses_the_run` after that
//! test had become `a_consuming_handle_parameter_hands_the_resource_over`. This
//! gate reads the profile at run time and requires every `test(...)` predicate to
//! name a test declaration under a crate's `tests/`, and every `binary(...)`
//! predicate to name a test target file, so a rename must move its bound in the
//! same edit.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

/// A filter predicate kind, spelled as the tag it carries in a filter expression.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    Test,
    Binary,
}

impl Kind {
    fn tag(self) -> &'static str {
        match self {
            Kind::Test => "test(",
            Kind::Binary => "binary(",
        }
    }
}

/// The checkout the profile is read from, resolved at run time so a test binary
/// that outlives its worktree still reads the tree it runs in.
fn root() -> PathBuf {
    ds_corpus_path::resolve("../../.config/nextest.toml")
        .parent()
        .and_then(Path::parent)
        .expect("the profile sits in the checkout's `.config`")
        .to_path_buf()
}

/// Every `test(...)` / `binary(...)` predicate in the profile's `filter` lines.
fn predicates(profile: &str) -> Vec<(Kind, String)> {
    let mut found = Vec::new();
    for line in profile.lines() {
        let Some((key, value)) = line.trim().split_once('=') else {
            continue;
        };
        if key.trim() != "filter" {
            continue;
        }
        let value = value.trim().trim_matches('"');
        for kind in [Kind::Test, Kind::Binary] {
            let tag = kind.tag();
            let mut from = 0;
            while let Some(offset) = value[from..].find(tag) {
                let start = from + offset + tag.len();
                let Some(end) = value[start..].find(')') else {
                    break;
                };
                found.push((kind, value[start..start + end].to_owned()));
                from = start + end + 1;
            }
        }
    }
    found
}

/// The live test declarations of every crate's `tests/`: a `fn` line directly
/// below a `#[test]` / `#[tokio::test]` attribute.
fn live_tests(root: &Path) -> HashSet<String> {
    let mut names = HashSet::new();
    let Ok(crates) = fs::read_dir(root.join("crates")) else {
        return names;
    };
    for crate_dir in crates.flatten() {
        collect_tests(&crate_dir.path().join("tests"), &mut names);
    }
    names
}

fn collect_tests(dir: &Path, names: &mut HashSet<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_tests(&path, names);
            continue;
        }
        if path.extension().is_none_or(|extension| extension != "rs") {
            continue;
        }
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        let mut attributed = false;
        for line in source.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with("#[") {
                attributed |= line.starts_with("#[test]") || line.starts_with("#[tokio::test]");
                continue;
            }
            if attributed {
                let declaration = line
                    .strip_prefix("fn ")
                    .or_else(|| line.strip_prefix("async fn "));
                if let Some((name, _)) = declaration.and_then(|rest| rest.split_once('(')) {
                    names.insert(name.to_owned());
                }
                attributed = false;
            }
        }
    }
}

/// The live test targets: a `tests/<target>.rs` file of any crate.
fn live_targets(root: &Path) -> HashSet<String> {
    let mut targets = HashSet::new();
    let Ok(crates) = fs::read_dir(root.join("crates")) else {
        return targets;
    };
    for crate_dir in crates.flatten() {
        let Ok(entries) = fs::read_dir(crate_dir.path().join("tests")) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            if let Some(target) = path.file_stem().and_then(|stem| stem.to_str()) {
                targets.insert(target.to_owned());
            }
        }
    }
    targets
}

/// The predicates no live declaration answers.
fn unresolved(
    predicates: &[(Kind, String)],
    tests: &HashSet<String>,
    targets: &HashSet<String>,
) -> Vec<String> {
    predicates
        .iter()
        .filter_map(|(kind, name)| {
            let live = match kind {
                Kind::Test => tests.contains(name),
                Kind::Binary => targets.contains(name),
            };
            (!live).then(|| format!("{}{name})", kind.tag()))
        })
        .collect()
}

/// Every override in the committed profile names a live test or test target.
#[test]
fn every_override_names_a_live_test() {
    let root = root();
    let profile = fs::read_to_string(root.join(".config/nextest.toml")).expect("the profile reads");
    let predicates = predicates(&profile);
    assert!(
        !predicates.is_empty(),
        "the profile carries no filter predicate"
    );
    let unresolved = unresolved(&predicates, &live_tests(&root), &live_targets(&root));
    assert!(
        unresolved.is_empty(),
        "the profile's overrides name no live test: {unresolved:?}"
    );
}

/// The checker answers both sides against declarations in this very file, so a
/// scan that reads nothing cannot pass as green.
#[test]
fn the_gate_reports_a_dead_name_and_clears_a_live_one() {
    let root = root();
    let (tests, targets) = (live_tests(&root), live_targets(&root));
    assert!(tests.contains("the_gate_reports_a_dead_name_and_clears_a_live_one"));
    assert!(targets.contains("nextest_profile"));
    let live = [
        (Kind::Test, "every_override_names_a_live_test".to_owned()),
        (Kind::Binary, "nextest_profile".to_owned()),
    ];
    assert_eq!(unresolved(&live, &tests, &targets), Vec::<String>::new());
    let dead = [
        (Kind::Test, "a_retitled_test_nobody_declares".to_owned()),
        (Kind::Binary, "a_retired_test_target".to_owned()),
    ];
    assert_eq!(unresolved(&dead, &tests, &targets), [
        "test(a_retitled_test_nobody_declares)",
        "binary(a_retired_test_target)",
    ]);
}

/// The extractor reads every predicate of a filter line and its two kinds.
#[test]
fn the_extractor_reads_every_predicate_of_a_filter_line() {
    let profile = [
        "[[profile.default.overrides]]",
        "filter       = \"binary(one) or test(two_words) or test(three)\"",
        "slow-timeout = { period = \"120s\", terminate-after = 2 }",
    ]
    .join("\n");
    let mut found = predicates(&profile);
    found.sort_by(|left, right| (left.0.tag(), &left.1).cmp(&(right.0.tag(), &right.1)));
    assert_eq!(found, [
        (Kind::Binary, "one".to_owned()),
        (Kind::Test, "three".to_owned()),
        (Kind::Test, "two_words".to_owned()),
    ]);
}
