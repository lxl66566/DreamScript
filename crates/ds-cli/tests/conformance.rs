//! The run-level golden gate over the conformance corpus: every corpus
//! file whose items are all run-stage (no reject item, nothing staged
//! for a later milestone) executes end to end through the `ds` binary in
//! source mode, and the golden stdout — pinned from live runs — carries
//! the observable behavior the differential corpus must keep
//! identical across tiers: the defaulted-parameter spellings, the
//! list[record] checked reads, the transitive dispatch chain, the
//! teardown deinit prints (their order deterministic across runs), and
//! the tutorial's show-interpolation and receiverless-default answers.
//!
//! Beside the single-file gate stands the package-fixture gate: the
//! multi-package corpus (conformance/packages/) composes producer and
//! consumer through the same binary paths.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use ds_check::corpus::{item_stages, stages};
use ds_diag::Files;
use ds_parse::parse;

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
    support::shared_dir("ds-cli-test-cache-")
}

fn corpus(name: &str) -> PathBuf {
    ds_corpus_path::file(name)
}

fn run_golden(name: &str, golden: &str) {
    let out = ds()
        .arg("run")
        .arg(corpus(name))
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "{name} failed: {out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        golden,
        "{name}: the golden stdout drifted"
    );
}

#[test]
fn trait_defaults_stages_one_authority_across_every_spelling() {
    // the omitted default and the written argument answer identically
    // through the dot and the qualified spelling, and the inherent
    // member keeps its own body default
    run_golden(
        "trait_defaults.ds",
        "int 12 12 13 13\nword 6 6 5\ngauge 7 11\n",
    );
}

#[test]
fn records_lists_read_whole_elements_through_the_checked_span() {
    // list_push stages whole record spans, the missing index answers on
    // the none side of the `.ok`/`.err` chain, and the field projections
    // sum over the explicit-index walk (4*9 + 2*25 + 8*3)
    run_golden(
        "records_lists.ds",
        "count 3 miss absent total 110\nfirst nut 36\n",
    );
}

#[test]
fn transitive_dispatch_rides_the_staged_evidence_area() {
    // the entering concrete site stages the serving body's whole
    // evidence area: the tells-for-list member dispatches through the
    // generic shows-for-list body at int, string, and one nested hop
    run_golden(
        "transitive_dispatch.ds",
        "got [n=6,n=7,]\ngot [x!,y!,]\ngot [[n=5,],]\n",
    );
}

#[test]
fn teardown_deinit_fires_at_the_own_exit_and_the_drain() {
    // the completing child's hook fires at its own frame exit ("freed
    // clean" before the boundary), and the cancel-cut child's kept frame
    // fires at the teardown drain ("freed cut" after "start cut", before
    // the timeout unions out) — the "never" line stays unreached
    run_golden(
        "teardown_deinit.ds",
        "ran clean\nfreed clean\nclean kept 0\nstart cut\nfreed cut\nt\n",
    );
}

#[test]
fn the_nursery_surface_joins_cuts_and_unions_payloads_out() {
    // the spawn-order join, the first-failure cut at safe points, the
    // completing child's deinit claim, and the payloaded cancel shapes:
    // a struct member's flat span read through the catch arm's fields,
    // and a generic application's one Ref word read through the list
    // natives
    run_golden(
        "nursery_surface.ds",
        "guarded kept 3\nt\nr\nran 1\nfreed 1\nclaim kept 0\ncode 3 payload\nlist 3\n",
    );
}

#[test]
fn a_recursive_nursery_block_drains_the_interlock_iteratively() {
    // a spawned child's body joining its own fresh nursery while an
    // enclosing drive owns the child stands one interlock frame per
    // recursion level; depth 2000 lands where the recursive driver
    // overflowed the process stack near depth 50
    run_golden("nursery_deep.ds", "three 0\ntwo-thousand 0\n");
}

#[test]
fn the_timeout_surface_races_answers_and_handles_the_deadline() {
    // the racer's whole answer span re-spanned into the call's
    // `t | timed_out` union at the parked call across the answering
    // shapes (a two-field record crossing whole beside the one-word
    // ones), and the deadline answered as the io taxonomy's own
    // member: a past deadline at once, a real one cutting a parked
    // racer with the `.err` fallback, a `?`-propagating helper, the
    // race under a nursery block, a nested race, and a looping racer
    // landing inside its deadline — run-stage, exit 0
    run_golden(
        "timeout_surface.ds",
        "scalar 41\nclosure hello thunk\nnamed 5\none field 4\nwhole 6 across\nat once \
         -9\nfallback 12\ngreen\nblock 5 6\nnested 7\nloop 1000000\n",
    );
}

#[test]
fn the_union_default_annotation_answers_the_member_construction() {
    // the `#[default]`-annotated case answers the union's default() — a
    // payloaded struct case through per-part defaults, a tuple case the
    // call — and a defaulting struct field typing the union answers the
    // same construction
    run_golden(
        "derive_default_union.ds",
        "tone=loud { volume: 0 } level=big(0) pick=loud { volume: 0 }\n",
    );
}

#[test]
fn the_comptime_fence_admits_pure_row_helpers() {
    // an ordinary fn admits by its own solved pure row, its body joining
    // the fenced evaluation (a two-hop chain riding the transitive
    // closure), the answer embedding at the call site, and the helper
    // still running on the runtime path
    run_golden("comptime_admission.ds", "kind=point flat=true\n");
}

#[test]
fn the_comptime_fence_admits_trap_row_helpers() {
    // a callee whose solved row is `trap` alone admits: the int-arithmetic helper and the
    // string-concat helper (its row the effects pass's unsolved-type over-approximation) join
    // the fenced evaluation with their answers embedding, and both still
    // run on the runtime path
    run_golden("comptime_trap_row.ds", "page!\n42\n");
}

#[test]
fn the_tutorial_surface_interpolates_and_defaults_end_to_end() {
    // the show-carrying holes over a derived struct, a payloaded enum
    // through the union, and an inherent member; the receiverless make
    // and default spellings; the enum case constructor's named payload
    // fields
    run_golden(
        "tutorial_surface.ds",
        "derived shape { label: nut, weight: 3 } / shape { label: nut, weight: 3 }\nunion loud { \
         volume: 7 }\ninherent gauge 4\ndefault 0 0 0\ncase true\n",
    );
}

#[test]
fn the_json_derive_families_round_trip_through_the_parser_and_writer() {
    // one declaration deriving both families: the optional list field's
    // presence, presence-empty, and absence survive the encode-decode
    // walk (the none-side observation beside the re-encoded document),
    // the enum's two unit cases and one struct-payload case answer both
    // directions, and every wrong shape answers parse_err — a
    // non-object, a missing required member, a wrong-typed member, an
    // unknown case name, a non-string non-object enum shape
    run_golden(
        "json_derive_roundtrip.ds",
        concat!(
            "{\"name\":\"ada\",\"rows\":[4,5]}\n",
            "{\"name\":\"ada\"}\n",
            "{\"name\":\"ada\",\"rows\":[4,5]} false\n",
            "{\"name\":\"ada\"} true\n",
            "{\"name\":\"ada\",\"rows\":[]} false\n",
            "parse_err\n",
            "parse_err\n",
            "parse_err\n",
            "\"left\"\n",
            "{\"times\":3}\n",
            "\"left\"\n",
            "\"right\"\n",
            "{\"times\":3}\n",
            "parse_err\n",
            "parse_err\n",
            "",
        ),
    );
}

#[test]
fn the_bytes_surface_renders_orders_and_crosses_the_bridges() {
    // the byte-list rendering (literal low bytes beside a high byte read
    // through the checked byte_at, empty printing bytes[]), the derive
    // families composing over a bytes part (the lexicographic
    // shorter-prefix-first order, the content hash), the utf8 bridges
    // round-tripping a multi-byte string with a lone lead byte answering
    // utf8_err, and list[bytes] answering content equality and
    // `contains` membership
    run_golden(
        "bytes_surface.ds",
        concat!(
            "bytes[1, 2, 195]\n",
            "bytes[]\n",
            "chunk { label: lead, data: bytes[97, 98] }\n",
            "-1 1 0\n",
            "true false\n",
            "6\n",
            "héllo\n",
            "utf8_err\n",
            "true false\n",
            "true false\n",
            "",
        ),
    );
}

#[test]
fn collection_equality_compares_nested_content_and_membership() {
    // the content-compare natives over the collections' one Ref word:
    // nested collections compose (a list of lists, a map over list
    // values, a struct field of list and map type), and `contains`
    // membership compares the element by its type (a list element over a
    // list of lists, a struct element whose fields are collections); the
    // float judge rides the one bit-structural word equality everywhere —
    // a NaN reflexive, the two zeros distinct keys and unequal elements
    run_golden(
        "collection_equality.ds",
        "nested true\nmatrix true\nfields true\nmember true\nfloat true\n",
    );
}

#[test]
fn the_json_width_vocabulary_round_trips_both_derive_families() {
    // byte/char/u32/bytes fields with their edge values through both
    // json derive families: byte and u32 as json numbers (the u32 words
    // built through the ambient's u32.of(x) conversion), char as its
    // one-character string, bytes as its number array (the empty payload
    // beside a spelled high byte), and every wrong-width or wrong-shape
    // decode answering parse_err
    run_golden(
        "json_width_roundtrip.ds",
        concat!(
            "{\"kind\":255,\"serial\":4294967295,\"mark\":\"é\",\"payload\":[0,255]}\n",
            "{\"kind\":0,\"serial\":0,\"mark\":\"q\",\"payload\":[]}\n",
            "{\"kind\":0,\"serial\":4294967295,\"mark\":\"é\",\"payload\":[0,255]}\n",
            "true\n",
            "true\n",
            "true\n",
            "",
        ),
    );
}

#[test]
fn the_arena_surface_builds_traverses_and_reuses() {
    // the handle table: the walk over the rows the inserts seeded
    // answers two hops, the at answers reading as counted values (a
    // mutating native on the shared-count answer landing on its copy,
    // cyclic building dead for reference elements until the read-side
    // aliasing round), the removal retires the slot the reuse reanswers
    // under the bumped generation, the handle crosses calls as a plain
    // int word, and the dangling probe stays uncalled — its trap is the
    // ds-cli arena_face suite's pin
    run_golden("arena_surface.ds", "walk 2\nreuse 0\ncrossed 7\n");
}

#[test]
fn the_string_view_surface_holds_cursors_into_a_shared_base() {
    // the zero-copy parsing face: the validated construction, the
    // checked char read, the composing slice, the content equality, and
    // the materializing text — every refusal answering the none member
    run_golden("string_view_surface.ds", "roundtrip dream\nrefused 3\n");
}

#[test]
fn the_place_chains_store_and_the_compound_operator_folds_through_them() {
    // the assignment sugar's whole surface through the binary: the field
    // paths, the subscript stores, the nestings, the map's key/value
    // staging, and the compound operator over every operator class, a
    // nested chain, the string `+=`, and a probe evaluated once (the
    // miss traps are the ds-lower place_assign suite's pins)
    run_golden(
        "place_stores.ds",
        "fields 30 359\nsubscripts 3201 150 304 221\ncompound 7 8606721 5084630 ax bax vw 212\n",
    );
}
/// The non-handle io spellings answer the io_err union: a failed write,
/// list, and size over an absent parent each land on the not_found class
/// and extract through the `.ok` handler, `?`, and match — no error line
/// prints and the run exits clean where the total spelling halted.
#[test]
fn the_fallible_io_spellings_answer_the_io_err_union() {
    run_golden(
        "io_fallible.ds",
        "write refused\nlist refused\nsize not_found\n",
    );
}

/// The inference over the difference-typed handlers: a handler
/// using its parameter at the handled type checks un-annotated (`e`
/// lands at io_err), a bare case label resolves inside the handler body
/// against the narrowed parameter, and the identity `.ok` handler
/// checks clean over the whole operand for the `.err` behind it — the
/// disjoint empty refusal class is retired.
#[test]
fn handler_parameters_take_the_handled_members() {
    // via_param answers on the io_err side (the absent path), label_body
    // on the parse_err side, and the identity chain keeps the operand
    // whole so the .err handler fires: fallback, -1, and the miss side
    run_golden(
        "handler_inference.ds",
        "io failed\n-1\n42\nfallback\nabsent\nada\n",
    );
}

/// The package-fixture gate beside the file gate: one directory per
/// fixture below conformance/packages/ — the consumer package root
/// `app/` (its `ds.pkg` manifest, the `main.ds` entry carrying the
/// corpus `// items:` header, and any same-package member files)
/// beside an optional producer package root the manifest's path dep
/// names (the producer sources plain members without headers). The
/// gate composes both sides through the real binary paths,
/// in deterministic fixture-name order: every fixture checks through
/// `ds check` beside its members when it declares no producer root (its
/// staged rejects are the fixture's own — printed, never fatal, one
/// diagnostic per reject item), and a fixture carrying a `run.golden`
/// runs through `ds run` and byte-pins it exactly like the single-file
/// corpus does; a fixture without a golden stays on the check leg alone
/// (a reject-staged fixture the run would refuse, or a check-only one
/// whose surface sits outside the lowering contract). The header
/// stages gate over every consumer-root file — the entry and any
/// same-package member carrying the items header, the reject count
/// reading the whole package, a plain member staying fully fatal under
/// the composed check. A cross-package fixture's run is its own check —
/// the consumer's compile types against the linked surface the
/// resolution serves — so the linked members the single-file corpus
/// cannot carry gate here.
#[test]
fn the_package_fixtures_compose_both_sides_and_pin_their_goldens() {
    let packages = ds_corpus_path::dir().join("packages");
    let mut fixtures: Vec<PathBuf> = fs::read_dir(&packages)
        .unwrap_or_else(|error| {
            panic!(
                "the package fixtures exist below {}: {error}",
                packages.display()
            )
        })
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .collect();
    fixtures.sort();
    assert!(
        fixtures.len() >= 5,
        "the package fixtures landed below {}",
        packages.display()
    );
    for fixture in fixtures {
        let name = fixture
            .file_name()
            .and_then(|name| name.to_str())
            .expect("the fixture directory names")
            .to_owned();
        let app = fixture.join("app");
        let entry = app.join("main.ds");
        // the consumer root's files in deterministic order: the entry
        // and any same-package member, each read once for both the
        // header staging below and the composed check
        let mut sources: Vec<(PathBuf, String)> = fs::read_dir(&app)
            .expect("the consumer root reads")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("ds"))
            .map(|path| {
                let source =
                    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
                (path, source)
            })
            .collect();
        sources.sort_by(|a, b| a.0.cmp(&b.0));
        // the header discipline over every consumer-root file: the items
        // header aligns with the parsed items exactly like the
        // single-file corpus, the entry carrying the header and a
        // member keeping the plain-file option, and the reject count
        // reading the whole package
        let mut rejects = 0usize;
        let mut staged_all: Vec<String> = Vec::new();
        for (path, source) in &sources {
            let member = path
                .file_name()
                .and_then(|member| member.to_str())
                .expect("the member file names")
                .to_owned();
            if stages(source).is_empty() {
                assert!(
                    path != &entry,
                    "{name}: the entry main.ds carries the items header"
                );
                continue;
            }
            let mut files = Files::new();
            let id = files.add_source(format!("{name}/app/{member}"), source);
            let ast =
                parse(&files, id).unwrap_or_else(|diags| panic!("{name}/{member}: {diags:?}"));
            let staged = item_stages(source, &ast)
                .unwrap_or_else(|| panic!("{name}/{member}: the header and the items disagree"));
            assert!(
                staged
                    .iter()
                    .all(|stage| !stage.stage.starts_with("unresolved")),
                "{name}/{member}: package fixtures stage no unresolved items"
            );
            rejects += staged
                .iter()
                .filter(|stage| stage.stage.starts_with("reject "))
                .count();
            staged_all.extend(staged.iter().map(|stage| stage.stage.clone()));
        }
        // the producer roots: every directory beside app/
        let producers = fs::read_dir(&fixture)
            .expect("the fixture directory reads")
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .count()
            .saturating_sub(1);
        // the check leg: the one-namespace fixtures gate beside their
        // members; a cross-package fixture's check is its run below
        if producers == 0 {
            let checks: Vec<PathBuf> = sources.iter().map(|(path, _)| path.clone()).collect();
            let out = ds()
                .arg("check")
                .args(&checks)
                .output()
                .expect("the binary runs");
            assert!(
                out.status.success(),
                "{name}: the composed check exits clean (stderr: {})",
                String::from_utf8_lossy(&out.stderr)
            );
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert_eq!(
                stderr.matches("error[").count(),
                rejects,
                "{name}: every reject item fires its one diagnostic: {stderr}"
            );
        }
        // the run leg: the golden's presence opts the fixture into the
        // composed run, byte-pinned exactly like the single-file corpus;
        // its absence keeps the fixture on the check leg alone — a
        // reject-staged fixture (the run would refuse) or a check-only
        // one whose surface sits outside the lowering contract
        let golden_path = fixture.join("run.golden");
        if golden_path.exists() {
            assert!(
                rejects == 0,
                "{name}: a reject-staged fixture carries no run golden"
            );
            let golden = fs::read_to_string(&golden_path)
                .unwrap_or_else(|error| panic!("{name}: the run golden reads: {error}"));
            let out = ds()
                .arg("run")
                .arg(&entry)
                .output()
                .expect("the binary runs");
            assert!(
                out.status.success(),
                "{name}: the composed run exits clean (stderr: {})",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(
                String::from_utf8_lossy(&out.stdout),
                golden,
                "{name}: the golden stdout drifted"
            );
        } else {
            assert!(
                rejects > 0
                    || staged_all
                        .iter()
                        .all(|stage| stage == "typecheck" || stage.starts_with('m')),
                "{name}: a fixture without a run golden gates through the check leg alone"
            );
        }
    }
}

#[test]
fn the_block_fn_surface_calls_siblings_and_persists_captures() {
    // the sibling call runs the recursion to the answer, the
    // capture-counter state persisting across three sibling calls
    // through the closure object's re-stores, and a nested declaration
    // composing with its enclosing fn's own body (the entry's unit
    // answer prints nothing)
    run_golden(
        "block_fn_surface.ds",
        "fib(10) = 55\ncounter = 3\nnested = 3\n",
    );
}
#[test]
fn the_box_surface_moves_stores_and_walks_the_recursive_chain() {
    // the constructor moves one value in, the handle copies and moves,
    // get/set answer through the member tier, unbox moves the held
    // value out (the container freeing at the last share, a surviving
    // holder reading a copy), the equality and show faces descend into
    // the held value, and the recursive chain declared through `box`
    // walks to six and dies with the wrapper's deinit
    run_golden(
        "box_surface.ds",
        "held 3\ncopied 3 3\nset 41\nsplit 82\ntotal 6\nboxed negative input\nunbox 11\nkept 5 \
         still 5\neq true true\nshow box(s) wrapshow { n: 3, b: box(4) }\nchain 7 dies\n",
    );
}

#[test]
fn the_float_surface_answers_the_family_and_the_ordering_pair() {
    // the math family's five completions over their IEEE rows, the
    // limiting rows staying total, and the float max/min members
    // ordering through the dot call with the comparison's own NaN
    // answer (the unit tail prints the run's own 0)
    run_golden(
        "float_surface.ds",
        "unary true\nlimits true\norder true\nnan true\ngeneric nan true\n",
    );
}

/// The corpus index's file list names every single-file corpus file
/// and nothing else: the table's first column and `conformance/*.ds`
/// are one set, so a corpus file without a row fails here instead of
/// drifting silently, and a removed file leaves no stale row.
#[test]
fn the_readme_file_list_names_every_corpus_file() {
    let root = ds_corpus_path::dir();
    let readme =
        fs::read_to_string(root.join("README.md")).expect("conformance/README.md is checked in");
    let mut rows: Vec<String> = readme
        .lines()
        .filter_map(|line| line.strip_prefix("| "))
        .filter_map(|line| line.split('|').next())
        .map(str::trim)
        .filter(|cell| Path::new(cell).extension().is_some_and(|ext| ext == "ds"))
        .map(str::to_owned)
        .collect();
    let mut files: Vec<String> = fs::read_dir(&root)
        .expect("the corpus directory reads")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter_map(|path| {
            (path.extension().is_some_and(|ext| ext == "ds"))
                .then(|| path.file_name().unwrap().to_string_lossy().into_owned())
        })
        .collect();
    rows.sort();
    files.sort();
    let unlisted: Vec<&String> = files.iter().filter(|file| !rows.contains(file)).collect();
    let orphaned: Vec<&String> = rows.iter().filter(|row| !files.contains(row)).collect();
    assert!(
        unlisted.is_empty() && orphaned.is_empty(),
        "the file list and conformance/*.ds disagree: unlisted {unlisted:?}, rows without a file \
         {orphaned:?}"
    );
}

/// The real-program corpus slice 1 (todo card corpus-real-programs): the
/// five first programs run byte-identically every invocation, the goldens
/// pinned from live runs. The records (compile pass rates, refusal code
/// distributions, workaround lines, runtime and memory, platform
/// identity) live in conformance/records-real-programs.md.
/// the CSV leg cleans (trim, casing, type checks) beside the JSON leg,
// dedup by id over both, per-region aggregates sorted by revenue, and
// the rejection histogram
#[test]
fn the_json_csv_cleaning_program_merges_and_aggregates() {
    run_golden(
        "real_json_csv_clean.ds",
        r"kept 13 rejected 8 duplicates 2
region revenue orders units avg_order
west        649.75   5 12 129.95
north       280.00   2 5 140.00
east        230.50   4 5 57.62
south       106.50   2 3 53.25
total revenue 1266.75 units 25
rejections:
  unknown region  x1
  bad amount not-a-number x1
  bad units  x1
  missing id x1
  negative amount x1
  json: missing units x1
  json: bad units x1
  json: unknown region x1
",
    );
}

/// the recorded transport under the real timer race, the transient-class
// retry policy with growing backoff, and the nursery probe joining the
// answers in spawn order
#[test]
fn the_rest_fetcher_program_races_deadlines_and_retries() {
    run_golden(
        "real_rest_fetcher.ds",
        r"GET https://api.ds.dev/orders (budget 4, deadline 50000000)
  attempt 1 connection refused (transient)
  attempt 2 connection refused (transient)
  attempt 3 delivered 24 bytes
  -> 200 OK 24 bytes, json object [orders]
GET https://api.ds.dev/users (budget 4, deadline 50000000)
  attempt 1 server timed out (transient)
  attempt 2 delivered 23 bytes
  -> 200 OK 23 bytes, json object [users]
GET https://api.ds.dev/report (budget 4, deadline 50000000)
  attempt 1 delivered 11 bytes
  -> 200 OK 11 bytes, json object [ok]
GET https://api.ds.dev/metrics (budget 3, deadline 50000000)
  attempt 1 connection reset (transient)
  attempt 2 connection reset (transient)
  attempt 3 connection reset (transient)
  -> gave up (connection reset)
GET https://api.ds.dev/health (budget 2, deadline 0)
  attempt 1 cut by the client deadline
  attempt 2 cut by the client deadline
  -> gave up (request deadline cut)
GET https://api.ds.dev/legacy (budget 3, deadline 50000000)
  attempt 1 net failure: no route to host (fatal)
  -> gave up (net failure: no route to host)
summary: fetched 3 gave_up 3 attempts 12 bytes 58
concurrent probe (spawn order):
  https://api.ds.dev/orders: 200 OK 24 bytes json object [orders]
  https://api.ds.dev/users: 200 OK 23 bytes json object [users]
  https://api.ds.dev/report: 200 OK 11 bytes json object [ok]
  https://api.ds.dev/metrics: gave up (connection reset)
  https://api.ds.dev/health: gave up (request deadline cut)
  https://api.ds.dev/legacy: gave up (net failure: no route to host)
",
    );
}

/// the line grammar's levels, the per-minute traffic, the per-service
// error and latency stats sorted by error count, the first and last
// error, and the malformed-line reasons
#[test]
fn the_log_analysis_program_buckets_traffic_and_services() {
    run_golden(
        "real_log_analysis.ds",
        r"lines 42 parsed 38 malformed 4
levels: INFO 26 WARN 5 ERROR 6 DEBUG 1
traffic by minute:
  12:00 requests 6 errors 1
  12:01 requests 6 errors 1
  12:02 requests 6 errors 1
  12:03 requests 4 errors 1
  12:04 requests 4 errors 1
  12:05 requests 4 errors 0
  12:06 requests 4 errors 1
  12:07 requests 4 errors 0
busiest minute 12:00 requests 6
services (errors desc):
  api     requests 19 errors 2 avg 28ms over 16
  db      requests 11 errors 2 avg 131ms over 3
  worker  requests 8 errors 2 avg 53ms over 5
first error: 12:00 api upstream refused (retry 1)
last error: 12:06 worker job 415 failed after 3 tries
malformed lines:
  bad timestamp x2
  unknown level x1
  too few fields x1
",
    );
}

/// the lexer's positioned tokens, the box-spelled expression tree, the
// statement grammar with mandatory else, checked division, and one
// fault case per error class
#[test]
fn the_expr_interpreter_program_lexes_parses_evaluates() {
    run_golden(
        "real_expr_interpreter.ds",
        r"== squares
out: 385
out: -385
out: 1
out: 3
out: 0
== countdown
out: 5
out: 4
out: 3
out: 2
out: 1
out: 0
out: 1
out: 0
== divide
error: division by zero at 7
== unknown
error: unknown name 'y' at 17
== typo
error: unexpected token at 12: wanted an expression, saw ';'
== badchar
error: bad character '#' at 10
",
    );
}

/// The subcommand CLI over the process face: the no-args run prints the
/// usage, the freq subcommand parses its value flags and folds case, the
/// find subcommand numbers its matches, and the unknown command answers
/// the usage on stderr with exit 2 — the staged argv driving every leg.
#[test]
fn the_cli_tool_program_dispatches_subcommands_over_staged_args() {
    let out = ds()
        .arg("run")
        .arg(corpus("real_cli_tool.ds"))
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "the no-args run exits clean");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        r"wordtool: text analysis over the embedded corpus
usage: wordtool <command> [flags] [args]
commands:
  help                      this text
  freq   [--min N] [--limit N] [--ignore-case]   word frequency
  find   <needle> [--ignore-case]               matching lines, numbered
  len                                          word length distribution
flags:
  --min N          words below N occurrences drop (freq)
  --limit N        only the first N rows print (freq)
  --ignore-case    fold the corpus to lower case first
"
    );
    let out = ds()
        .arg("run")
        .arg(corpus("real_cli_tool.ds"))
        .args([
            "--args=freq",
            "--args=--ignore-case",
            "--args=--min",
            "--args=3",
        ])
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "the freq run exits clean");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        r"words 104 distinct 5 min 3
is            12
the           10
a             8
are           5
that          3
"
    );
    let out = ds()
        .arg("run")
        .arg(corpus("real_cli_tool.ds"))
        .args(["--args=find", "--args=immutable"])
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "the find run exits clean");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        r"matches for 'immutable':
3: Strings are immutable; bindings are immutable by default; mutation is one visible window.
"
    );
    let out = ds()
        .arg("run")
        .arg(corpus("real_cli_tool.ds"))
        .args(["--args=bogus"])
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(2), "the unknown command answers 2");
    assert_eq!(
        out.stdout,
        [] as [u8; 0],
        "the error leg keeps stdout empty"
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        r"wordtool: unknown command 'bogus'
wordtool: text analysis over the embedded corpus
usage: wordtool <command> [flags] [args]
commands:
  help                      this text
  freq   [--min N] [--limit N] [--ignore-case]   word frequency
  find   <needle> [--ignore-case]               matching lines, numbered
  len                                          word length distribution
flags:
  --min N          words below N occurrences drop (freq)
  --limit N        only the first N rows print (freq)
  --ignore-case    fold the corpus to lower case first
"
    );
}
