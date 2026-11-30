//! The tutorial's fences are the only copy of what the tutorial teaches,
//! so a stale spelling there lands silently: this gate extracts every
//! `ts` fence from the checked-in tutorial source, runs it through the
//! `ds` binary over a private cache root, and pins its outcome.
//!
//! One mechanism, one golden: `tests/goldens/tutorial_fences.golden`
//! carries one block per fence, keyed by the section heading's slug and
//! the fence's ordinal inside that section,
//!
//! ```text
//! === values-and-bindings/1 run
//! draws differ true
//! === modules-and-script-mode/2 refused
//! DS4019
//! ```
//!
//! A `run` block is the fence's exact stdout. A `refused` block is the
//! fence's diagnostic codes, deduplicated and sorted, or its stderr line
//! when the refusal carries no code. A block's bytes are its lines, each
//! newline-terminated. A fence the golden does not list fails, and so
//! does a golden entry without a matching fence, so the tutorial stays
//! the single source of the snippets rather than a corpus duplicate. A
//! deliberate change re-pins the blocks the failure report prints.
//!
//! The fence info string carries the one marker the gate reads: the
//! `refuses` token (the fence header spelled as the `ts` language beside
//! `refuses`) declares the fence's refusal deliberate pedagogy (a
//! declaration showcase that lowers no `main`, an error the prose walks
//! through). The marker is asserted, not decorative: an unmarked fence
//! must run — its refusal is broken content — and a marked fence must
//! refuse — a deliberate refusal that runs means the pedagogy drifted.
//! Every refused golden block therefore sits behind a marked fence, so a
//! reader can tell the fences meant to fail from the fences that broke.

use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::Read,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

mod support;

/// The tutorial the fences extract from, relative to this crate's
/// manifest (the tests' working directory).
const TUTORIAL: &str = "../../docs/en/tutorial.md";
/// The pinned outcomes, relative to this crate's manifest.
const GOLDEN: &str = "tests/goldens/tutorial_fences.golden";
/// One fence answers in milliseconds; the budget bounds a wedged run.
const FENCE_BUDGET: Duration = Duration::from_secs(20);
/// The status poll interval while a fence runs.
const POLL: Duration = Duration::from_millis(2);
/// How many fences run at once; each spawn is a cold compile of one
/// small script, so the gate holds its wall budget under lane load.
const LANES: usize = 4;

/// One extracted fence: the heading it sits under and its source bytes.
struct Fence {
    /// The `##` heading as written, for the failure report.
    section: String,
    /// The heading's slug, the golden key's prefix.
    slug: String,
    /// The fence's ordinal inside its section, 1-based.
    ordinal: usize,
    /// The fence's first source line, 1-based in the tutorial.
    line: usize,
    /// The fence body, newline-terminated.
    source: String,
    /// The info string spelled the `refuses` marker: the fence's refusal
    /// is deliberate pedagogy, never broken content.
    deliberate: bool,
}

impl Fence {
    /// The golden's key: the section slug and the fence's ordinal.
    fn key(&self) -> String {
        format!("{}/{}", self.slug, self.ordinal)
    }

    /// The fence's tutorial position for a failure report.
    fn at(&self) -> String {
        format!("{} (docs/en/tutorial.md:{})", self.section, self.line + 1)
    }
}

/// Every `ts` fence in tutorial order; a fence before any heading keys
/// its section as `top`.
fn fences(tutorial: &str) -> Vec<Fence> {
    let lines: Vec<&str> = tutorial.lines().collect();
    let mut fences = Vec::new();
    let mut section = "top".to_owned();
    let mut slug = "top".to_owned();
    let mut ordinal = 0;
    let mut i = 0;
    while i < lines.len() {
        if let Some(heading) = lines[i].strip_prefix("## ") {
            heading.trim().clone_into(&mut section);
            slug = slug_of(&section);
            ordinal = 0;
        } else if lines[i].trim_end() == "```ts" || lines[i].trim_end() == "```ts refuses" {
            let deliberate = lines[i].trim_end() == "```ts refuses";
            let start = i + 1;
            let end = start
                + lines[start..]
                    .iter()
                    .position(|line| line.trim_end() == "```")
                    .unwrap_or_else(|| panic!("the fence at line {start} closes"));
            ordinal += 1;
            fences.push(Fence {
                section: section.clone(),
                slug: slug.clone(),
                ordinal,
                line: start,
                source: lines[start..end].join("\n") + "\n",
                deliberate,
            });
            i = end;
        }
        i += 1;
    }
    fences
}

/// The heading's key prefix: its lowercase alphanumeric runs joined by
/// single dashes.
fn slug_of(heading: &str) -> String {
    let mut slug = String::new();
    for c in heading.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    slug.trim_end_matches('-').to_owned()
}

/// The pinned outcomes: one entry per fence, the kind (`run`/`refused`)
/// beside the expected bytes, verbatim between entry headers.
fn pinned() -> BTreeMap<String, (String, String)> {
    let mut entries = BTreeMap::new();
    let mut current: Option<(String, String)> = None;
    let mut body = String::new();
    let text = fs::read_to_string(GOLDEN)
        .unwrap_or_else(|error| panic!("{GOLDEN} is checked in: {error}"));
    for line in text.lines() {
        match line.strip_prefix("=== ") {
            None => {
                if current.is_some() {
                    body.push_str(line);
                    body.push('\n');
                }
            },
            Some(header) => {
                if let Some((key, kind)) = current.take() {
                    entries.insert(key, (kind, body.clone()));
                    body.clear();
                }
                let (key, kind) = header
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("the entry header `{line}` is `=== <key> <kind>`"));
                assert!(
                    kind == "run" || kind == "refused",
                    "the entry header `{line}` names a known kind"
                );
                current = Some((key.to_owned(), kind.to_owned()));
            },
        }
    }
    if let Some((key, kind)) = current {
        entries.insert(key, (kind, body));
    }
    entries
}

/// One fence's observed outcome: the kind beside the bytes the golden
/// pins for that kind.
fn outcome(success: bool, stdout: &str, stderr: &str) -> (&'static str, String) {
    if success {
        return ("run", stdout.to_owned());
    }
    let mut codes: Vec<&str> = stderr
        .split("error[")
        .skip(1)
        .filter_map(|tail| tail.split(']').next())
        .collect();
    codes.sort_unstable();
    codes.dedup();
    let body = if codes.is_empty() {
        format!("{}\n", stderr.lines().next().unwrap_or_default())
    } else {
        codes.join("\n") + "\n"
    };
    ("refused", body)
}

/// Runs one fence over the private cache root inside the budget, killing
/// it when it wedges so the gate reports a hang instead of blocking.
fn run(fence: &Path, cache: &Path, at: &str) -> (&'static str, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ds"))
        .current_dir(fence.parent().expect("the fence file sits in a directory"))
        .env("DS_CACHE", cache)
        .arg("run")
        .arg(fence)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the ds binary spawns");
    let deadline = Instant::now() + FENCE_BUDGET;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut stdout = String::new();
                let mut stderr = String::new();
                if let Some(mut pipe) = child.stdout.take() {
                    pipe.read_to_string(&mut stdout)
                        .expect("the fence's stdout reads");
                }
                if let Some(mut pipe) = child.stderr.take() {
                    pipe.read_to_string(&mut stderr)
                        .expect("the fence's stderr reads");
                }
                return outcome(status.success(), &stdout, &stderr);
            },
            Ok(None) if Instant::now() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                panic!("{at} wedged past {FENCE_BUDGET:?}");
            },
            Ok(None) => thread::sleep(POLL),
            Err(error) => panic!("{at}: the fence's status reads: {error}"),
        }
    }
}

/// Every fence's observed outcome in tutorial order, run over a lane
/// pool so the cold compiles overlap.
fn outcomes(fences: &[Fence]) -> Vec<(&'static str, String)> {
    let width = fences.len().div_ceil(LANES).max(1);
    let parts: Vec<Vec<(&'static str, String)>> = thread::scope(|scope| {
        let lanes: Vec<_> = fences
            .chunks(width)
            .map(|chunk| {
                scope.spawn(move || {
                    let dir = support::guarded_dir("ds-cli-tutorial-fence-");
                    let cache = support::shared_dir("ds-cli-tutorial-fence-cache-");
                    chunk
                        .iter()
                        .map(|fence| {
                            let path = dir.join(format!("{}.ds", fence.key().replace('/', "-")));
                            fs::write(&path, &fence.source).expect("the fence file writes");
                            run(&path, &cache, &fence.at())
                        })
                        .collect()
                })
            })
            .collect();
        lanes
            .into_iter()
            .map(|lane| lane.join().expect("a fence lane joins"))
            .collect()
    });
    let mut outcomes = Vec::new();
    for lane in parts {
        for (kind, body) in lane {
            outcomes.push((kind, body));
        }
    }
    outcomes
}

#[test]
fn every_tutorial_fence_answers_its_pinned_outcome() {
    let tutorial = fs::read_to_string(TUTORIAL)
        .unwrap_or_else(|error| panic!("{TUTORIAL} is checked in: {error}"));
    let fences = fences(&tutorial);
    // an extraction regression would otherwise gate an empty set green
    assert!(
        fences.len() >= 30,
        "the tutorial carries its fences, {} extracted",
        fences.len()
    );
    let pinned = pinned();
    let mut drift: Vec<String> = Vec::new();
    let mut covered: BTreeSet<String> = BTreeSet::new();
    for (fence, (kind, body)) in fences.iter().zip(outcomes(&fences)) {
        let key = fence.key();
        covered.insert(key.clone());
        let block = format!("=== {key} {kind}\n{body}");
        // the marker is the truth gate beside the golden: an unmarked
        // fence runs, a marked fence refuses — anything else is broken
        // content or drifted pedagogy, whichever message names
        let deliberate_holds = if fence.deliberate { kind == "refused" } else { kind == "run" };
        if !deliberate_holds {
            drift.push(format!(
                "{}: {}",
                fence.at(),
                if fence.deliberate {
                    "the fence marked `refuses` ran clean; the pedagogy drifted, so unmark it or \
                     restore the refusal"
                        .to_owned()
                } else {
                    "the unmarked fence refused, so the content is broken: fix the snippet, or \
                     mark a deliberate refusal with the ```ts refuses info string"
                        .to_owned()
                },
            ));
            continue;
        }
        match pinned.get(&key) {
            Some((pinned_kind, pinned_body)) if pinned_kind == kind && pinned_body == &body => {},
            _ => drift.push(format!(
                "{}: the pinned outcome drifted; observed:\n{block}",
                fence.at()
            )),
        }
    }
    for key in pinned.keys() {
        if !covered.contains(key) {
            drift.push(format!(
                "the golden pins {key}, which the tutorial no longer carries"
            ));
        }
    }
    assert!(
        drift.is_empty(),
        "{} tutorial fence(s) drifted; re-pin the observed blocks:\n{}",
        drift.len(),
        drift.join("\n")
    );
}
