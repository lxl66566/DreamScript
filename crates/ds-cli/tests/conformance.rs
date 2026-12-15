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
//! The tier-pair leg rides every run-item golden: the gate host drives
//! each golden a second time under the loader seam's own `--tier2` ask
//! and byte-pins the identical bytes (the package-fixture run goldens,
//! the seeded-root real programs through fresh-root twins, the native
//! binding run beside them), and the gate false stages nothing — skip,
//! never failure, the differential's degradation convention.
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
    run_golden_with(name, golden, &[]);
}

/// The tier-pair leg's one decision point: a verified stencil build
/// answers the loader seam's own `--tier2` ask, every other host
/// answers no ask — the twin stages nothing and the leg skips, never
/// fails (the differential's degradation convention). The gate rides
/// the parameter so the forced-false probe pins both faces on every
/// host.
fn tier_pair_ask(gate: bool) -> Option<&'static str> {
    gate.then_some("--tier2")
}

/// The golden run with extra scheduler asks prepended — the
/// `--multithread-executor` leg the nursery hook pins ride, the same
/// golden bytes answering under the worker drives. The tier twin rides
/// beside it: on the gate host the same binary answers the same argv
/// under the `--tier2` ask and byte-pins the identical bytes.
fn run_golden_with(name: &str, golden: &str, extra: &[&str]) {
    run_golden_in_dir(name, golden, extra, Path::new(env!("CARGO_MANIFEST_DIR")));
}

/// The golden ride whose corpus writes a scratch file at its working
/// directory: the spawn-capture round writes, reads back, and removes
/// one named file there, so each test rides in a private temp dir —
/// two rides sharing the manifest directory remove each other's
/// scratch under a parallel gate and the read-back answers unreadable.
fn run_golden_scratching(name: &str, golden: &str, extra: &[&str]) {
    let dir = support::guarded_dir("ds-cli-golden-scratch-");
    run_golden_in_dir(name, golden, extra, &dir);
}

fn run_golden_in_dir(name: &str, golden: &str, extra: &[&str], dir: &Path) {
    let out = ds()
        .arg("run")
        .args(extra)
        .current_dir(dir)
        .arg(corpus(name))
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "{name} failed: {out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        golden,
        "{name}: the golden stdout drifted"
    );
    if let Some(ask) = tier_pair_ask(ds_jit::word1::available()) {
        let out = ds()
            .arg("run")
            .arg(ask)
            .args(extra)
            .current_dir(dir)
            .arg(corpus(name))
            .output()
            .expect("the binary runs");
        assert!(out.status.success(), "{name} tier 2 failed: {out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            golden,
            "{name}: the tier-2 stdout drifted from the golden"
        );
    }
}

/// The seeded programs' tier twin: a seeded root mutates under its
/// drive, so the twin answers a fresh guarded root of its own and
/// byte-pins the tier-1 drive's own bytes — one extra drive, the same
/// binary, the same argv with the ask staged beside them.
fn tier_pair_seeded(program: &str, prefix: &str, tier1: &[u8]) {
    if let Some(ask) = tier_pair_ask(ds_jit::word1::available()) {
        let root = support::guarded_dir(prefix);
        let out = ds()
            .arg("run")
            .arg(ask)
            .arg(corpus(program))
            .arg(format!("--args={}", root.display()))
            .output()
            .expect("the binary runs");
        assert!(out.status.success(), "{program} tier 2 failed: {out:?}");
        assert_eq!(
            out.stdout.as_slice(),
            tier1,
            "{program}: the tier-2 seeded drive drifted from the tier-1 drive's own bytes"
        );
    }
}

/// The tier-pair decision's forced-false probe: both faces pinned on
/// every host — a forced-false gate answers no ask (the leg stages
/// nothing, skip never failure), the gate-true face answers the loader
/// seam's own `--tier2` ask staged beside the item's argv.
#[test]
fn the_tier_pair_decision_stages_the_ask_only_on_the_gate() {
    assert_eq!(
        tier_pair_ask(false),
        None,
        "the forced-false gate stages nothing: the leg skips"
    );
    assert_eq!(
        tier_pair_ask(true),
        Some("--tier2"),
        "the gate-true face stages the seam's own ask"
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
fn trait_default_consume_answers_per_impl_receiver_facts() {
    // the consuming default body over a claim-free copyable impl keeps
    // the caller's value (the copy discipline), the qualified spelling
    // answers identically, and the move-self default body over a
    // claim-carrying impl keeps its move story
    run_golden(
        "trait_default_consume.ds",
        "point 7 still 7 qualified 7\ntoken 9\n",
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
        "derived shape { label: \"nut\", weight: 3 } / shape { label: \"nut\", weight: 3 }\nunion \
         loud { volume: 7 }\ninherent gauge 4\ndefault 0 0 0\ncase true\n",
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
    // utf8_err, list[bytes] answering content equality and `contains`
    // membership, and the byte parts joining end to end (the multi-chunk
    // answer, the empty list the empty block, one part a fresh copy)
    run_golden(
        "bytes_surface.ds",
        concat!(
            "bytes[1, 2, 195]\n",
            "bytes[]\n",
            "chunk { label: \"lead\", data: bytes[97, 98] }\n",
            "-1 1 0\n",
            "true false\n",
            "6\n",
            "héllo\n",
            "utf8_err\n",
            "true false\n",
            "true false\n",
            "bytes[97, 98, 99, 100, 101, 102]\n",
            "0 true\n",
            "",
        ),
    );
}

#[test]
fn the_list_surface_joins_strings_and_scalars() {
    // the join section's rows: the string rows (the separator between
    // neighbors, the empty list answering the empty one) beside the
    // scalar row rendering through the elements' own text impls — an
    // int list and a bool list through one answer
    run_golden(
        "lists_surface.ds",
        concat!("alpha,beta,gamma|\n", "3, 1, 4|true/false\n"),
    );
}

#[test]
fn the_container_show_face_renders_the_construction_spelling() {
    // the ambient's list, map, tuple, and none show impls: the
    // single-line compact construction spelling through the parts' own
    // instances (strings quoted and escaped, floats dotted), nesting
    // composing, empty containers and the absence sentinel spelling
    // their own shapes, a derived record's fields and an enum's payload
    // rendering in declaration order, and str plus the interpolation
    // answering the same face over a container (no raw container face
    // exists); the second list line re-shows the rendered spelling as
    // the literal it parses back from, the round-trip sanity over the
    // spellings a list literal admits
    run_golden(
        "container_show.ds",
        concat!(
            "rec { name: \"ada\", xs: [1, 2, 3] }\n",
            "rec { name: \"ada\", xs: [1, 2, 3] }\n",
            "rec { name: \"ada\", xs: [1, 2, 3] }\n",
            "[[1, 2], [3], []]\n",
            "[[1, 2], [3], []]\n",
            "{\"k\": 5, \"a\": 1}\n",
            "{}\n",
            "{\"row\": [\"x\", \"y\"]}\n",
            "[]\n",
            "(7, \"hi\", 2.5)\n",
            "none\n",
            "line { pts: [1, 2] }\n",
            "dot\n",
            "[\"x\", \"y\"]\n",
            "(1, \"a\")\n",
            "(1, none)\n",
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
fn the_collection_value_semantics_copy_at_each_shared_alias() {
    // a mutating member at a shared count copies before writing: the
    // alias's push stays invisible at the other name, the aliased
    // for-loop mutation leaves the iterated collection intact, a map
    // value's mutation lands on the read copy, and the box's store
    // copies at its alias — while the arena's shared handle shows the
    // insert at the alias and takes the const receiver's own insert
    run_golden(
        "collection_value_semantics.ds",
        "alias 2 3\nloop 2 2 4\nmapval 0 1\nbox 6 5\narena 1 1\narena const 1\n",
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
    // mutating native on the shared-count answer landing on its copy),
    // the removal retires the slot the reuse reanswers under the bumped
    // generation, the handle crosses calls as a plain int word, the
    // checked reference mints over a live handle and its copy reads and
    // compares equal, and the dangling probe stays uncalled — its trap
    // is the ds-cli arena_face suite's pin
    run_golden("arena_surface.ds", "walk 2\nreuse 0\ncrossed 7\nref 0\n");
}

#[test]
fn the_channel_payload_doors_fire_once_at_the_ending_death() {
    // a delivered element's claim transfers to the receiving binding and
    // fires at its death, a never-delivered buffered element fires at the
    // channel's death (the send being the handle's last use), the guarded
    // union's error arm releases silently, and the close-and-drain door
    // serves the buffered element past the terminal fact, answers the
    // drained `none` miss, and reads the idempotent second close — the
    // received claim firing at the frame's own death door
    run_golden(
        "chan_surface.ds",
        "got 1\nheld 1 gone\nheld 2 gone\nsent\nerror\ndrained 3\nmiss none\nclosed true\nheld 3 \
         gone\n",
    );
}

#[test]
fn the_channel_deadline_twins_answer_past_deadlines_at_once() {
    // a past deadline bounds only the wait: a blocked send and a starved
    // receive answer the io taxonomy's timed_out at once, while the
    // buffered read and the free slot answer the ok span under the same
    // past deadline
    run_golden(
        "chan_deadline_surface.ds",
        "blocked=-1 drained=5 stocked=7 starved=-4\n",
    );
}

#[test]
fn the_string_view_surface_holds_cursors_into_a_shared_base() {
    // the zero-copy parsing face: the validated construction, the
    // checked char read, the composing slice, the content equality, and
    // the materializing text — every refusal answering the none member
    run_golden("string_view_surface.ds", "roundtrip dream\nrefused 3\n");
}

/// The string walk and the direct covered-union seat in one program: the
/// code-point walk's scalar count folds each scalar's UTF-8 width beside
/// the O(1) byte length (the two agreeing over multi-byte text), the
/// prefix and suffix facts classify each line's marker, and a
/// member-keyed covered union renders each note's callout per runtime
/// member on a direct binding and through a one-Tag-word list element.
#[test]
fn the_string_walk_report_renders_each_union_member() {
    run_golden(
        "string_walk_report.ds",
        r"heading scalars 16 bytes 17 widths 17 ! Déployer l'API
quote scalars 10 bytes 14 widths 14 > 世界 watch
question scalars 12 bytes 12 widths 12 plain twist?
plain scalars 13 bytes 16 widths 16 plain twist 𐌰
lines 4 scalars 51 bytes 59 line-widths 59
byte_len 62 widths 62 stable true
note scalars 54 wide 4 ascii 50
head true tail true headings 1 questions 1
callout loud margin
styles [loud, margin]
style loud
style margin
",
    );
}

/// The multi-word union receiver keeps the one-word belt: the ambient
/// container face over `list[int | none]` and the `show` derived over an
/// optional field refuse at the show dispatch's one-word gate now (the
/// check seat the lowering door hides behind), exit 1, stdout empty, the
/// gate's width sentence at each render's own span and no DS4009 past it.
#[test]
fn the_multi_word_union_receivers_refuse_at_the_belt() {
    let out = ds()
        .arg("run")
        .arg(corpus("union_belt_refusal.ds"))
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(1), "the refusal exits 1");
    assert_eq!(out.stdout, [] as [u8; 0], "the refusal keeps stdout empty");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("error[DS2001]")
            && stderr.contains("spans more than one word")
            && stderr.contains("spans a tag word beside its payload")
            && stderr.contains("union_belt_refusal.ds:11:3"),
        "the refusal names the gate: {stderr}"
    );
    assert!(
        !stderr.contains("DS4009"),
        "the lowering door stays unreachable: {stderr}"
    );
}

#[test]
fn the_tagless_application_crosses_every_position_and_compares() {
    // a single-case generic enum application's tagless span read off a
    // struct field, handed through a return, and destructured out of a
    // tuple, the wider union's tagless member dispatch on both sides
    // (the application beside a non-member answer), and a generic
    // application atom comparing bare, as a struct field, as a tuple
    // element, and as a list element — every position's differing word
    // answering unequal
    run_golden(
        "tagless_application.ds",
        "field 6\nreturn 4\ntuple 15\nunion 9 0\nequality true\n",
    );
}

#[test]
fn the_generic_application_surface_mints_its_cases_per_position() {
    // a multi-case generic enum application per position: the payloaded
    // case's named-field construction, the generic fn instantiating over
    // each applied shape, the application as one member of a wider union
    // (its tag tested before the case's, the struct payload read), the
    // nested application as a payload, the unit arm, and the qualified
    // case spellings constructing and discriminating
    run_golden(
        "generic_application_surface.ds",
        "size 1 0 1\nwide 7 0 1 2\nnested 20 0\nnamed 5 0 11\n",
    );
}

#[test]
fn the_member_clause_stages_its_bound_at_every_site() {
    // a member's own generic clause instantiates per solved shape: the
    // inherent member and the trait impl's member each answer the int
    // and string clause sites through the bound's own serving instance
    run_golden(
        "member_clause_surface.ds",
        "inherent 7 \"x\"\ntrait 8 \"y\"\n",
    );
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
            if let Some(ask) = tier_pair_ask(ds_jit::word1::available()) {
                let out = ds()
                    .arg("run")
                    .arg(ask)
                    .arg(&entry)
                    .output()
                    .expect("the binary runs");
                assert!(out.status.success(), "{name} tier 2 failed: {out:?}");
                assert_eq!(
                    String::from_utf8_lossy(&out.stdout),
                    golden,
                    "{name}: the tier-2 golden drifted"
                );
            }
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
         still 5\neq true true\nshow box(\"s\") wrapshow { n: 3, b: box(4) }\nres 1 \
         gone\nreplaced\nres 2 gone\nclaim 0\ntaken 3\nres 3 gone\ntake 0\nguarded\nres 4 \
         gone\nguard 0\nchain 7 dies\n",
    );
}

#[test]
fn the_borrowed_box_reads_answer_one_word_and_fire_the_hook_once() {
    // the one-word claimed read answers in a helper frame whose widest
    // site is the read itself, and the scalar-word and Ref-word held
    // values read into a const fire the container's hook exactly once at
    // the container's own death — the const alias carrying no claim of its
    // own and the read keeping the container alive
    run_golden(
        "box_borrowed_reads.ds",
        "res 1 gone\nread 1\ngot 7\nres 7 gone\ngot 9\ntagged 9 gone\n",
    );
}

/// The var over a claimed borrowed read: the check verb refuses the
/// reach extension — DS3005 naming the copy-out-of-a-borrow seam (a
/// second claim beside the container's own would fire the hook twice),
/// exit 1, stdout empty.
#[test]
fn the_var_over_a_claimed_read_refuses_at_the_check() {
    // the corpus header stages the refusal item, so the check verb
    // reports the gate over its staged noise and the run verb exits 1
    let checked = ds()
        .arg("check")
        .arg(corpus("box_borrowed_reads_refusal.ds"))
        .output()
        .expect("the binary runs");
    let stderr = String::from_utf8_lossy(&checked.stderr);
    assert!(
        stderr.contains("error[DS3005]") && stderr.contains("copied-out answer is a borrow"),
        "the check refusal names the seam: {stderr}"
    );
    let out = ds()
        .arg("run")
        .arg(corpus("box_borrowed_reads_refusal.ds"))
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(1), "the run refusal exits 1");
    assert_eq!(
        out.stdout,
        [] as [u8; 0],
        "the run refusal keeps stdout empty"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("error[DS3005]") && stderr.contains("copied-out answer is a borrow"),
        "the run refusal names the seam: {stderr}"
    );
}

#[test]
fn the_completed_childs_exit_hooks_fire_before_the_join_reports() {
    // the unused claimed box and the capturing closure fire at the
    // child's own death, before the join reports — the same bytes the
    // multithread executor's worker drives answer below
    run_golden(
        "nursery_exit_hooks.ds",
        "res 1 gone\nbox joined 1\nres 2 gone\nclosure joined 2\n",
    );
}

#[test]
fn the_child_exit_hooks_fire_the_same_under_the_multithread_executor() {
    run_golden_with(
        "nursery_exit_hooks.ds",
        "res 1 gone\nbox joined 1\nres 2 gone\nclosure joined 2\n",
        &["--multithread-executor"],
    );
}

#[test]
fn the_cross_store_join_fire_lands_at_the_joiners_next_boundary() {
    // the child's returned claimed box crosses into the joiner's store:
    // the fire posts to the decing side's queue and lands after the
    // joiner's first print, exactly once — the multithread executor
    // answering the same bytes below
    run_golden(
        "crossstore_join_fire.ds",
        "first\nres 4 gone\ncarried 1\njoined 1\n",
    );
}

#[test]
fn the_cross_store_fire_lands_the_same_under_the_multithread_executor() {
    run_golden_with(
        "crossstore_join_fire.ds",
        "first\nres 4 gone\ncarried 1\njoined 1\n",
        &["--multithread-executor"],
    );
}

#[test]
fn the_capture_hooks_fire_once_per_claim_in_capture_order() {
    // the deinit capture beside sibling captures fires its own window
    // alone, the two claims fire in capture order across two calls, and
    // the catchall binder over the captured union leaves the object's
    // fire the only one
    run_golden(
        "closure_capture_hooks.ds",
        "dying 3\n5\ndying 1\ndying 2\nread 3 3\ndying 6\nread 6\n",
    );
}

/// The consuming move-out of a captured copy — the catchall answering
/// the whole binding — checks clean and refuses at the lowering door
/// (DS4009, the copy-out rule the closure object's hook fact owns).
#[test]
fn the_consuming_move_out_of_a_capture_refuses_at_the_lowering_door() {
    let out = ds()
        .arg("run")
        .arg(corpus("closure_capture_refusal.ds"))
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(1), "the refusal exits 1");
    assert_eq!(out.stdout, [] as [u8; 0], "the refusal keeps stdout empty");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("error[DS4009]") && stderr.contains("copied out of a borrow"),
        "the refusal names the seam: {stderr}"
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

#[test]
fn the_float_negation_answers_the_signed_zero_and_the_double_flip() {
    // the unary `-` over floats answers the IEEE negate end to end: the
    // signed zero carries its own sign away (`-(0.0)` reads `-0.0`, the
    // word the `0.0 - x` fold cannot produce under the bit-structural
    // equality), a NaN answers the sign-flipped word, the nested `--x`
    // answers its operand, and the block-local const spelling answers
    // the runtime words (the tier twin rides the golden: the writer
    // refuses the op and the interpreted fallback answers the same
    // bytes)
    run_golden(
        "float_negation.ds",
        "values true\nzero true\ndouble true\nconst true\nnan true\n",
    );
}

/// The positional member read's own corpus: the entries/zip/enumerate
/// consumption through `.0`/`.1`, the method chain over a projected
/// element, the nested tuple arm matching through its literal leaves,
/// and a claim-carrying element's repeated borrow reads keeping its
/// claim armed past the tuple's death (the fire lands once, inside the
/// reader's own frame, so the golden is stable across the drop-order
/// lanes)
#[test]
fn tuple_projection_consumes_the_pair_surfaces() {
    run_golden(
        "tuple_projection.ds",
        "a=1 b=2 c=3 \n10x 20y \n2:30 1:20 0:10 \ndeep 32\narm firstxab\nid 7\nid 7\nfree 7\n",
    );
}

/// The corpus index's file list names every single-file corpus file
/// and nothing else: the table's first column and the corpus's `.ds`
/// files — the flat directory and the library staging beside it — are
/// one set, so a corpus file without a row fails here instead of
/// drifting silently, and a removed file leaves no stale row. The
/// package fixtures own their gate's table above.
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
    let mut files: Vec<String> = Vec::new();
    for dir in [root.clone(), root.join("library")] {
        files.extend(
            fs::read_dir(&dir)
                .unwrap_or_else(|error| panic!("{} reads: {error}", dir.display()))
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .filter_map(|path| {
                    (path.extension().is_some_and(|ext| ext == "ds"))
                        .then(|| path.file_name().unwrap().to_string_lossy().into_owned())
                }),
        );
    }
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

/// The real-program corpus, first half: the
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
        r#"GET https://api.ds.dev/orders (budget 4, deadline 50000000)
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
  class net_other { msg: "no route to host" }
  -> gave up (net failure: no route to host)
summary: fetched 3 gave_up 3 attempts 13 bytes 58
concurrent probe (spawn order):
  https://api.ds.dev/orders: 200 OK 24 bytes json object [orders]
  https://api.ds.dev/users: 200 OK 23 bytes json object [users]
  https://api.ds.dev/report: 200 OK 11 bytes json object [ok]
  https://api.ds.dev/metrics: gave up (connection reset)
  https://api.ds.dev/health: gave up (request deadline cut)
  https://api.ds.dev/legacy: gave up (net failure: no route to host)
"#,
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
/// usage, the freq subcommand rides the @std args_parse split (the valued
/// `--min=N` word, a repeated flag keeping its last value), the find
/// subcommand takes its needle positionally with `--` staging a
/// dash-prefixed needle, and the unknown flag, the malformed number, and
/// the unknown command answer the usage on stderr with exit 2.
fn cli_tool_usage() -> &'static str {
    r"wordtool: text analysis over the embedded corpus
usage: wordtool <command> [flags] [args]
commands:
  help                      this text
  freq   [--min=N] [--limit=N] [--ignore-case]   word frequency
  find   <needle> [--ignore-case]               matching lines, numbered
  len                                          word length distribution
flags:
  --min=N          words below N occurrences drop (freq)
  --limit=N        only the first N rows print (freq)
  --ignore-case    fold the corpus to lower case first
  --               ends the flags, the words after it positional"
}

#[test]
fn the_cli_tool_program_dispatches_subcommands_over_staged_args() {
    let usage = cli_tool_usage();
    let out = ds()
        .arg("run")
        .arg(corpus("real_cli_tool.ds"))
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "the no-args run exits clean");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("{usage}\n"),
        "the no-args run prints the usage"
    );
    let out = ds()
        .arg("run")
        .arg(corpus("real_cli_tool.ds"))
        .args(["--args=freq", "--args=--ignore-case", "--args=--min=3"])
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "the freq run exits clean");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        r"words 104 distinct 60 min 3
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
        .args([
            "--args=freq",
            "--args=--min=5",
            "--args=--min=3",
            "--args=--ignore-case",
        ])
        .output()
        .expect("the binary runs");
    assert!(
        out.status.success(),
        "the repeated-flag run exits clean: {out:?}"
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        r"words 104 distinct 60 min 3
is            12
the           10
a             8
are           5
that          3
",
        "the repeated flag keeps its last value"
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
        .args(["--args=find", "--args=--", "--args=--min"])
        .output()
        .expect("the binary runs");
    assert!(
        out.status.success(),
        "the terminator run exits clean: {out:?}"
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "matches for '--min':\n(no matches)\n",
        "the words after `--` stage positionally"
    );
    let out = ds()
        .arg("run")
        .arg(corpus("real_cli_tool.ds"))
        .args(["--args=freq", "--args=--bogus"])
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(2), "the unknown flag answers 2");
    assert_eq!(
        out.stdout,
        [] as [u8; 0],
        "the error leg keeps stdout empty"
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!("wordtool: unknown flag '--bogus'\n{usage}\n"),
        "the refusal names the flag word beside the usage"
    );
    let out = ds()
        .arg("run")
        .arg(corpus("real_cli_tool.ds"))
        .args(["--args=freq", "--args=--min=abc"])
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(2), "the malformed number answers 2");
    assert_eq!(
        out.stdout,
        [] as [u8; 0],
        "the error leg keeps stdout empty"
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!("wordtool: flag --min needs a number, saw 'abc'\n{usage}\n"),
        "the refusal names the flag and the word beside the usage"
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
        format!("wordtool: unknown command 'bogus'\n{usage}\n"),
        "the refusal names the command beside the usage"
    );
}

/// The real-program corpus, remaining half: the
/// remaining five loads. Three run from staged argv roots (a fresh
/// guarded temp dir each, the programs printing relative paths only, so
/// the goldens never depend on where the root sits), the tested library
/// package runs under `ds test`, and the native binding runs over a
/// package whose manifest pins a C-ABI fixture the test builds itself.
///
/// the directory sync program: the whole-tree mirror, the scratch sweep,
/// the converged second sync, and the final report
#[test]
fn the_directory_sync_program_mirrors_cleans_and_reports() {
    let out = ds()
        .arg("run")
        .arg(corpus("real_dir_sync.ds"))
        .output()
        .expect("the binary runs");
    assert!(
        out.status.success(),
        "the no-args run prints the usage and exits clean"
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "dirsync: mirrors the tree at <root>/src into <root>/mirror and cleans scratch \
         files\nusage: dirsync <root>\nrounds:\n\x20 1. seed the source tree and mirror it \
         whole\n\x20 2. clean scratch suffixes (.tmp, .bak) out of the source, mutate the\n\x20    \
         tree, and resync so the mirror converges\nthe report prints relative paths only, so any \
         root answers identically\n"
    );
    let root = support::guarded_dir("ds-cli-conformance-dirsync-");
    let out = ds()
        .arg("run")
        .arg(corpus("real_dir_sync.ds"))
        .arg(format!("--args={}", root.display()))
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "the seeded run exits clean: {out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "== sync 1\n\x20 copy docs/guides/quickstart.md (45 bytes)\n\x20 copy docs/guides/tour.md \
         (38 bytes)\n\x20 copy docs/readme.md (42 bytes)\n\x20 copy draft.tmp (33 bytes)\n\x20 \
         copy lib/old.ds (33 bytes)\n\x20 copy lib/util.ds (35 bytes)\n\x20 copy lib/util.ds.bak \
         (35 bytes)\n\x20 copy notes/a.txt (9 bytes)\n\x20 copy readme.txt (51 bytes)\n\x20 plan: \
         9 copied 0 overwritten 0 removed 0 rmdir 0 skipped\n== cleanup (.tmp, .bak)\n\x20 \
         removed draft.tmp\n\x20 removed lib/util.ds.bak\n\x20 swept 2 scratch file(s)\n== sync \
         2\n\x20 copy docs/news.md (39 bytes)\n\x20 overwrite docs/readme.md (was 42, now 53 \
         bytes)\n\x20 copy tools/build.ds (24 bytes)\n\x20 remove draft.tmp\n\x20 remove \
         lib/old.ds\n\x20 remove lib/util.ds.bak\n\x20 remove notes/a.txt\n\x20 rmdir notes\n\x20 \
         plan: 2 copied 1 overwritten 4 removed 1 rmdir 4 skipped\n== mirror report\n\x20 45 \
         docs/guides/quickstart.md\n\x20 38 docs/guides/tour.md\n\x20 39 docs/news.md\n\x20 53 \
         docs/readme.md\n\x20 35 lib/util.ds\n\x20 51 readme.txt\n\x20 24 tools/build.ds\n\x20 \
         files 7 dirs 4 bytes 285\n"
    );
    tier_pair_seeded(
        "real_dir_sync.ds",
        "ds-cli-conformance-dirsync-twin-",
        &out.stdout,
    );
}

/// the rec catalog through both format legs: the fault report, the
/// minified json document read back identical, the quoted csv read back
/// identical, and the decade histogram
#[test]
fn the_format_conversion_program_round_trips_json_and_csv() {
    let out = ds()
        .arg("run")
        .arg(corpus("real_format_convert.ds"))
        .output()
        .expect("the binary runs");
    assert!(
        out.status.success(),
        "the no-args run prints the usage and exits clean"
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "convert: the catalog at <root>/catalog.rec converts to json and csv, both documents read \
         back and compared\nusage: convert <root>\nthe reports print relative paths and record \
         data only, so any root answers identically\n"
    );
    let root = support::guarded_dir("ds-cli-conformance-convert-");
    let out = ds()
        .arg("run")
        .arg(corpus("real_format_convert.ds"))
        .arg(format!("--args={}", root.display()))
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "the seeded run exits clean: {out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "conversion faults: 4\n\x20 record 5 (b5): missing title\n\x20 record 6 (b6): year is not \
         a number: 'nineteen'\n\x20 record 7: duplicate id 'b1'\n\x20 record 8 (b7): unknown key \
         'rating'\nkept 4 record(s)\n== catalog.json\n[{\"id\":\"b1\",\"title\":\"DreamScript, a \
         field guide\",\"author\":\"Ada \
         Lovelace\",\"year\":2026,\"tags\":[\"language\",\"tools\"],\"price_cents\":2999},{\"id\":\
         \"b2\",\"title\":\"The \\\"quoted\\\" compiler\",\"author\":\"Grace \
         Hopper\",\"year\":1970,\"tags\":[\"compilers\",\"history\"],\"price_cents\":1250},{\"id\"\
         :\"b3\",\"title\":\"Portability Notes\",\"author\":\"Someone \
         Else\",\"year\":1999,\"price_cents\":123},{\"id\":\"b4\",\"title\":\"Structures\",\"\
         author\":\"Niklaus Wirth\",\"year\":1976,\"price_cents\":400}]\njson round trip: 4 \
         record(s) identical\n== \
         catalog.csv\nid,title,author,year,tags,price_cents\nb1,\"DreamScript, a field \
         guide\",Ada Lovelace,2026,language;tools,2999\nb2,\"The \"\"quoted\"\" compiler\",Grace \
         Hopper,1970,compilers;history,1250\nb3,Portability Notes,Someone \
         Else,1999,,123\nb4,Structures,Niklaus Wirth,1976,,400\ncsv round trip: 4 record(s) \
         identical\ndecades:\n\x20 1970s x2\n\x20 1990s x1\n\x20 2020s x1\n"
    );
    tier_pair_seeded(
        "real_format_convert.ds",
        "ds-cli-conformance-convert-twin-",
        &out.stdout,
    );
}

/// the build script over the four-package graph: the unknown-dep
/// refusal, and the three staleness builds (nothing cached, the app
/// edit alone, the core edit rebuilding the dependents)
#[test]
fn the_build_script_program_stamps_and_rebuilds_by_content() {
    let out = ds()
        .arg("run")
        .arg(corpus("real_build_script.ds"))
        .output()
        .expect("the binary runs");
    assert!(
        out.status.success(),
        "the no-args run prints the usage and exits clean"
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "build: writes a four-package ds graph under <root>/graph and builds it under \
         <root>/build\nusage: build <root>\nthe rounds:\n\x20 1. the initial build (the broken \
         package refused, the rest in dependency order)\n\x20 2. the empty round (every package \
         cached)\n\x20 3. the app edit (one package rebuilds)\n\x20 4. the core edit (the \
         dependents rebuild transitively)\nthe digests are content folds, so any root answers \
         identically\n"
    );
    let root = support::guarded_dir("ds-cli-conformance-buildscript-");
    let out = ds()
        .arg("run")
        .arg(corpus("real_build_script.ds"))
        .arg(format!("--args={}", root.display()))
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "the seeded run exits clean: {out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "== writing the graph\n\x20 app: 2 member(s), 2 dep(s)\n\x20 bad: 1 member(s), 1 \
         dep(s)\n\x20 core: 1 member(s), 0 dep(s)\n\x20 net: 1 member(s), 1 dep(s)\ndependency \
         check: package 'bad' depends on unknown 'ghost'\n== round 1: the initial build\n\x20 \
         build core digest 29b60429d829a68e\n\x20 build net digest 43c300cb6d53c316\n\x20 build \
         app digest 58e12d09213f2eb6\n\x20 round: 3 built 0 cached\n== round 2: no changes\n\x20 \
         cache core digest 29b60429d829a68e\n\x20 cache net digest 43c300cb6d53c316\n\x20 cache \
         app digest 58e12d09213f2eb6\n\x20 round: 0 built 3 cached\n== round 3: the app member \
         grew\n\x20 cache core digest 29b60429d829a68e\n\x20 cache net digest \
         43c300cb6d53c316\n\x20 build app digest -1607b42c472f5503 (was 58e12d09213f2eb6)\n\x20 \
         round: 1 built 2 cached\n== round 4: the core member moved\n\x20 build core digest \
         43199b95e36576e1 (was 29b60429d829a68e)\n\x20 build net digest 79305ff4a679c007 (was \
         43c300cb6d53c316)\n\x20 build app digest 5c4e3641a74d260b (was -1607b42c472f5503)\n\x20 \
         round: 3 built 0 cached\n"
    );
    tier_pair_seeded(
        "real_build_script.ds",
        "ds-cli-conformance-buildscript-twin-",
        &out.stdout,
    );
}

/// The URL router program over the http face's pure surface: the route
/// table composes through router(), the hit captures and percent-decodes
/// its `:word` segment with the query split off the target, the wrong
/// method on a matched path answers 405, a path no pattern matches 404,
/// and the decode and status-text helpers answer beside — no listener is
/// opened, the socket-framing facts staying with the http_server fixture
/// suite (the corpus's scripted-transport convention)
#[test]
fn the_url_router_program_routes_constructed_requests() {
    run_golden(
        "real_url_router.ds",
        "200 word alfa 405 404\ndecoded word a b\na b\nNot Found\nOK\n",
    );
}

/// The tested library package (conformance/packages/real_library): the
/// discovery list in ascending order, and the passing suite's output
/// with the per-test wall times normalized away, byte-pinned.
#[test]
fn the_tested_library_package_passes_its_ds_test_suite() {
    let root = ds_corpus_path::dir().join("packages/real_library/app");
    let out = ds()
        .arg("test")
        .arg("--list")
        .arg(&root)
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "the list run exits clean");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "edit_distance.ds\nfreq.ds\nslug.ds\ntitle.ds\nwrap.ds\n"
    );
    let out = ds()
        .arg("test")
        .arg(&root)
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "the suite passes: {out:?}");
    let normalized: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|line| match line.rfind(" (") {
            Some(at) if line.ends_with(')') && line[..at].contains(" ... ") => {
                line[..at].to_owned()
            },
            _ => line.to_owned(),
        })
        .collect();
    let pinned = normalized.join("\n") + "\n";
    assert_eq!(
        pinned,
        "test edit_distance.ds ... ok\ntest freq.ds ... ok\ntest slug.ds ... ok\ntest title.ds \
         ... ok\ntest wrap.ds ... ok\ntest result: ok. 5 passed; 0 failed; 5 total\n"
    );
}

/// The native-library binding program's harness: the host's rustc builds
/// the fixture C-ABI library (a cdylib, no C toolchain), the store
/// installs it under the identity the root's manifest pins, `ds save`
/// installs the package, and the run byte-pins the report — every
/// C answer beside the pure-ds reference's own.
const NATIVE_FIXTURE_SOURCE: &str = r#"
use std::cell::UnsafeCell;

struct Scratch(UnsafeCell<[u8; 64]>);

unsafe impl Sync for Scratch {}

static SCRATCH: Scratch = Scratch(UnsafeCell::new([0; 64]));

#[repr(C)]
pub struct DsPair {
    ptr: *const u8,
    len: usize,
}

fn fill(bytes: &[u8]) -> DsPair {
    let scratch = unsafe { &mut *SCRATCH.0.get() };
    scratch[..bytes.len()].copy_from_slice(bytes);
    DsPair { ptr: scratch.as_ptr(), len: bytes.len() }
}

fn read<'a>(data: *const u8, len: usize) -> &'a [u8] {
    if data.is_null() {
        return &[];
    }
    unsafe { std::slice::from_raw_parts(data, len) }
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_fnv(data: *const u8, len: usize) -> i64 {
    let mut h: i64 = -3780766303436895579;
    for &byte in read(data, len) {
        h = (h ^ i64::from(byte)).wrapping_mul(1099511628211);
    }
    h
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_upper(data: *const u8, len: usize) -> DsPair {
    let upper: Vec<u8> = read(data, len)
        .iter()
        .map(|&byte| if byte.is_ascii_lowercase() { byte - 32 } else { byte })
        .collect();
    fill(&upper)
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_mix(a: i64, b: i64, c: i64) -> i64 {
    a.wrapping_mul(31)
        .wrapping_add(b.wrapping_mul(17))
        .wrapping_add(c)
}

#[unsafe(no_mangle)]
pub extern "C" fn ds_weight(data: *const u8, len: usize, scale: f64) -> f64 {
    // the fold seeds +0.0 (an empty tally answers a positive zero, the
    // same word the ds reference answers — std's Sum seeds -0.0)
    let tally: f64 = read(data, len)
        .iter()
        .fold(0.0, |acc, &byte| acc + f64::from(byte));
    tally * scale
}
"#;

/// The fixture library's file name per platform: the loader-recognized
/// spelling rustc emits for a cdylib.
fn native_library_name() -> &'static str {
    if cfg!(windows) {
        "dscli_native_fixture.dll"
    } else if cfg!(target_os = "macos") {
        "libdscli_native_fixture.dylib"
    } else {
        "libdscli_native_fixture.so"
    }
}

/// The host's target triple, the spelling the root's manifest pins.
fn native_host_triple() -> &'static str {
    if cfg!(all(target_arch = "x86_64", target_os = "windows")) {
        "x86_64-pc-windows-msvc"
    } else if cfg!(all(target_arch = "aarch64", target_os = "windows")) {
        "aarch64-pc-windows-msvc"
    } else if cfg!(all(target_arch = "x86_64", target_os = "linux")) {
        "x86_64-unknown-linux-gnu"
    } else if cfg!(all(target_arch = "aarch64", target_os = "linux")) {
        "aarch64-unknown-linux-gnu"
    } else if cfg!(all(target_arch = "x86_64", target_os = "macos")) {
        "x86_64-apple-darwin"
    } else if cfg!(all(target_arch = "aarch64", target_os = "macos")) {
        "aarch64-apple-darwin"
    } else {
        "unknown-unknown"
    }
}

/// Compiles the fixture C-ABI library with the host's rustc and answers
/// its bytes. Cargo sets `RUSTC` for the test binary, so a build failure
/// is a test failure carrying rustc's own stderr — never a silent pass.
fn build_native_fixture(dir: &Path) -> Vec<u8> {
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let source = dir.join("fixture.rs");
    fs::write(&source, NATIVE_FIXTURE_SOURCE).expect("the fixture source writes");
    let out = dir.join(native_library_name());
    let built = Command::new(rustc)
        .arg("--edition=2024")
        .arg("--crate-type=cdylib")
        .arg("--crate-name=dscli_native_fixture")
        .arg(&source)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap_or_else(|error| panic!("the fixture's rustc runs: {error}"));
    assert!(
        built.status.success(),
        "the fixture cdylib builds (rustc stderr: {})",
        String::from_utf8_lossy(&built.stderr)
    );
    fs::read(&out).expect("the built fixture reads back")
}

#[test]
fn the_native_binding_program_runs_over_the_installed_artifact() {
    let work = support::guarded_dir("ds-cli-conformance-native-");
    let dylib = build_native_fixture(&work);
    let identity = ds_pkg::artifact_content_hash(&dylib);
    let root = work.join("root");
    fs::create_dir_all(&root).expect("the root dir creates");
    fs::write(
        root.join("ds.pkg"),
        format!(
            "name = \"app\"\nversion = \"0.1.0\"\n\n[artifacts]\nmath = {{ ver = \"1.0.0\", \
             target = \"{}\", hash = \"blake3:{identity}\" }}\n",
            native_host_triple()
        ),
    )
    .expect("the manifest writes");
    fs::write(
        root.join("main.ds"),
        fs::read(corpus("real_native_binding.ds")).expect("the corpus program reads"),
    )
    .expect("the package source writes");
    let cache = test_cache();
    ds_pkg::Store::open(&cache)
        .install_artifact(identity, &dylib)
        .expect("the fixture library installs into the store");
    let saved = ds()
        .arg("save")
        .arg(&root)
        .output()
        .expect("the binary runs");
    assert!(saved.status.success(), "ds save exits 0: {saved:?}");
    let out = ds()
        .arg("run")
        .arg(root.join("main.ds"))
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "the bound run exits clean: {out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "fnv 'Hello, binding!': c 8492890395436258755 ds 8492890395436258755 match\nfnv \
         'DreamScript': c 5530406300577120487 ds 5530406300577120487 match\nfnv '': c \
         -3780766303436895579 ds -3780766303436895579 match\nfnv 'native-library round': c \
         3625510587207935272 ds 3625510587207935272 match\nfnv \
         'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa': c -8327215555527191803 ds -8327215555527191803 \
         match\nupper 'Hello, binding!': c HELLO, BINDING! ds HELLO, BINDING! match\nupper \
         'DreamScript': c DREAMSCRIPT ds DREAMSCRIPT match\nupper '': c  ds  match\nupper \
         'native-library round': c NATIVE-LIBRARY ROUND ds NATIVE-LIBRARY ROUND match\nupper \
         'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa': c AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA ds \
         AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA match\nmix (1, 2, 3): c 68 ds 68 match\nmix (0, 0, 0): \
         c 0 ds 0 match\nmix (17, 31, 45): c 1099 ds 1099 match\nmix (-5, 9, 2): c 0 ds 0 \
         match\nweight 'Hello, binding!': c 2680.0 ds 2680.0 match\nweight 'DreamScript': c \
         2236.0 ds 2236.0 match\nweight '': c 0.0 ds 0.0 match\nweight 'native-library round': c \
         4066.0 ds 4066.0 match\nweight 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa': c 6208.0 ds 6208.0 \
         match\nsummary: 19 of 19 checks match\n",
        "the native report: every C answer beside the pure-ds reference's own"
    );
    let tier1 = out.stdout.clone();
    if let Some(ask) = tier_pair_ask(ds_jit::word1::available()) {
        let twin = ds()
            .arg("run")
            .arg(ask)
            .arg(root.join("main.ds"))
            .output()
            .expect("the binary runs");
        assert!(
            twin.status.success(),
            "the tier-2 bound run exits clean: {twin:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&twin.stdout),
            String::from_utf8_lossy(&tier1),
            "the tier-2 bound run drifted from the tier-1 drive's own bytes"
        );
    }
}

#[test]
fn the_is_narrow_rebases_the_multi_case_application_member() {
    // the is narrow onto a multi-case generic application held beside a
    // foreign member re-bases the binder at the member's region word:
    // the narrowed match reads the payload per case, the wrong-case arm
    // slides to the matching one, the foreign member answers the else
    // branch, and the single-case narrow keeps its tagless layout
    run_golden(
        "applied_union_narrow.ds",
        "scalar 1 0 7\nstruct 23 9\nslide 5 5 7\nsingle 4 3\n",
    );
}

#[test]
fn the_error_box_routes_the_boxed_member_out_and_extracts_the_payload() {
    // the explicit conversion entering from parse_json's and
    // utf8_decode's own taxonomy members beside the of spelling minting
    // a boxed answer, ? carrying the boxed member out through the
    // boundary's return union across frames, and the boundary
    // extracting the payload through the is narrow's field reads and
    // the member arms
    run_golden(
        "error_box_surface.ds",
        "ok\nbytes (name not utf-8)\npair name not utf-8\n41\ntext at 2 (cfg malformed)\ntext at \
         0 (port not an int)\nboxed cfg malformed\npayload parse_err\nclean 41\n",
    );
}

/// The check/run parity face: `.ok` over a plain receiver checked clean
/// and trapped DS4009 at run ("the checker accepted it"); the receiver
/// gate refuses at the check, both verbs report the one diagnostic at
/// the call's own span, and the DS4009 door is unreachable. The valid
/// tagged receivers keep running — the shadowing free fn's plain call
/// answers, the error union's `.err` handler dispatches.
#[test]
fn the_handler_over_a_plain_receiver_refuses_at_the_check_not_the_run() {
    let dir = support::guarded_dir("ds-cli-ds4009-parity-");
    let refused = dir.join("handler_plain_receiver.ds");
    fs::write(
        &refused,
        "const v = 5.ok((x: int) => x)\nprintln(\"${v}\")\n",
    )
    .expect("the fixture writes");
    for verb in ["check", "run"] {
        let out = ds()
            .arg(verb)
            .arg(&refused)
            .output()
            .expect("the binary runs");
        assert_eq!(out.status.code(), Some(1), "{verb} refuses");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("error[DS2001]")
                && stderr
                    .contains("`.err`/`.ok` dispatch a union receiver; `int` carries no tag word")
                && stderr.contains("handler_plain_receiver.ds:1:11"),
            "{verb} reports the gate at the call's own span: {stderr}"
        );
        assert!(
            !stderr.contains("DS4009"),
            "{verb} never reaches the lowering door: {stderr}"
        );
    }

    // The shadowed native's plain call keeps running: the free fn claims
    // the site, the deterministic dispatch answers the user body.
    let shadow = dir.join("first_shadow_plain.ds");
    fs::write(
        &shadow,
        "fn first(xs: list[int]) -> int { 99 }\nprintln(\"${[7, 8].first()}\")\n",
    )
    .expect("the fixture writes");
    let out = ds()
        .arg("run")
        .arg(&shadow)
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(0), "the shadow answers");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "99\n");

    // The tagged receivers keep running: the error union's `.err`
    // handler dispatches its tag and the kept member flows.
    let union = dir.join("handler_err_union.ds");
    fs::write(
        &union,
        concat!(
            "enum my_err { timeout, nope }\n",
            "fn g(b: bool) -> int | my_err::timeout {\n",
            "  if b { 3 } else { my_err::timeout }\n",
            "}\n",
            "const v = g(true).err((e: my_err::timeout) => 1)\n",
            "println(\"${v}\")\n",
        ),
    )
    .expect("the fixture writes");
    let out = ds()
        .arg("run")
        .arg(&union)
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(0), "the union handler runs");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "3\n");
}

/// The container show face's check/run parity: the wide-element render
/// (a list carrier over a two-word element) checks clean and renders —
/// the copy's element seat is an assumption seat the checker's records
/// name no dispatch for, the discovery anticipates it, and the
/// re-seated dispatch enters the tuple face's planned per-shape body at
/// the whole staged span. The keyed-union hole keeps its check-gate
/// refusal (the keyed tier's floor, both verbs reporting the one
/// diagnostic at the render's own span, the DS4009 door unreachable),
/// and the served renders keep running beside them: the direct tuple
/// hole and the tuple carrier over one-word parts.
#[test]
fn the_wide_element_container_seat_renders_re_seated() {
    let dir = support::guarded_dir("ds-cli-showwide-parity-");
    let re_seated = dir.join("list_tuple_show.ds");
    fs::write(
        &re_seated,
        concat!(
            "fn main() -> int {\n",
            "  const xs: list[(int, string)] = [(1, \"a\"), (2, \"b\")]\n",
            "  println(\"${xs}\")\n",
            "  0\n",
            "}\n",
        ),
    )
    .expect("the fixture writes");
    // the concrete substitution checks clean (the gate stood down for
    // the per-instance copy route); the container's element dispatch
    // re-seats into the tuple face's generic member, whose per-shape
    // body the discovery anticipates at the assumption seat — the copy
    // enters it at the whole staged span and the render answers
    let out = ds()
        .arg("run")
        .arg(&re_seated)
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(0), "the seat renders");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "[(1, \"a\"), (2, \"b\")]\n",
        "the wide element answers its render"
    );
    let checked = ds()
        .arg("check")
        .arg(&re_seated)
        .output()
        .expect("the binary runs");
    assert_eq!(checked.status.code(), Some(0), "the checker stands down");

    // the keyed-union face: the anonymous union hole's receiver spans a
    // tag word beside its payload, the keyed chain stages it as one word
    let union = dir.join("union_hole_show.ds");
    fs::write(
        &union,
        "fn main() -> int {\n  const x: int | none = 5\n  println(\"${x}\")\n  0\n}\n",
    )
    .expect("the fixture writes");
    for verb in ["check", "run"] {
        let out = ds()
            .arg(verb)
            .arg(&union)
            .output()
            .expect("the binary runs");
        assert_eq!(out.status.code(), Some(1), "{verb} refuses");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("error[DS2001]")
                && stderr.contains("`show` over the union refuses")
                && stderr.contains("spans a tag word beside its payload")
                && stderr.contains(
                    "= note: extract a member first (`unwrap_or` on an optional), or narrow with \
                     `is` or a `match`"
                )
                && stderr.contains("union_hole_show.ds:3:12"),
            "{verb} reports the gate at the hole's own span: {stderr}"
        );
        assert!(
            !stderr.contains("DS4009"),
            "{verb} never reaches the lowering door: {stderr}"
        );
    }

    // the served renders keep running: the direct tuple hole and the
    // tuple carrier whose parts each span one word
    let served = dir.join("tuple_hole_show.ds");
    fs::write(
        &served,
        concat!(
            "fn main() -> int {\n",
            "  println(\"${(1, \"a\")}\")\n",
            "  println((1, none).show())\n",
            "  0\n",
            "}\n",
        ),
    )
    .expect("the fixture writes");
    let out = ds()
        .arg("run")
        .arg(&served)
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(0), "the served renders run");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "(1, \"a\")\n(1, none)\n",
        "the tuple hole and the tuple carrier answer their renders"
    );
}

/// The free-call face's re-seat: a free generic fn call whose serving
/// body dispatches over the bound variable re-seats that dispatch inside
/// the per-instance copy the concrete site plans, so the wide argument
/// renders through the serving body directly. The keyed-union face keeps
/// the keyed tier's floor (pinned beside the container face), and the
/// demandless shapes keep running: the wrapper body over a wide struct
/// and the boundless fn over a wide tuple.
#[test]
fn the_free_generic_wide_argument_runs_re_seated() {
    let dir = support::guarded_dir("ds-cli-freewide-parity-");
    let re_seated = dir.join("free_wide_call.ds");
    fs::write(
        &re_seated,
        concat!(
            "struct w { a: int, b: int }\n",
            "trait shows { fn show(self) -> string }\n",
            "impl shows for w { fn show(self) -> string { \"w\" } }\n",
            "fn shout[t: shows] (x: t) -> string { x.show() }\n",
            "fn main() -> int {\n",
            "  println(shout(w { a: 1, b: 2 }))\n",
            "  0\n",
            "}\n",
        ),
    )
    .expect("the fixture writes");
    let out = ds()
        .arg("run")
        .arg(&re_seated)
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(0), "the re-seated call runs");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "w\n",
        "the wide argument renders through the re-seated dispatch"
    );

    // the demandless shapes keep running: the wrapper body declares the
    // bound and never dispatches over the variable, the boundless fn
    // declares no bound at all — each site plans its own instance
    let served = dir.join("free_wide_served.ds");
    fs::write(
        &served,
        concat!(
            "struct w { a: int, b: int }\n",
            "trait shows { fn show(self) -> string }\n",
            "impl shows for w { fn show(self) -> string { \"w\" } }\n",
            "fn wrap[t: shows] (x: t) -> t { x }\n",
            "fn echo[t] (x: t) -> t { x }\n",
            "fn main() -> int {\n",
            "  var x = wrap(w { a: 7, b: 8 })\n",
            "  println(\"a=${x.a}b=${x.b}\")\n",
            "  var p = echo((1, \"z\"))\n",
            "  var (_, s) = p\n",
            "  println(s)\n",
            "  0\n",
            "}\n",
        ),
    )
    .expect("the fixture writes");
    let out = ds()
        .arg("run")
        .arg(&served)
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(0), "the demandless shapes run");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "a=7b=8\nz\n",
        "the wide struct and the wide tuple answer whole"
    );
}

/// The check/run parity face for the cancel boundary: a spawned body's
/// `cancel` payload over an enclosing fn that returns no union checked
/// clean and trapped DS4009 at run ("the checker accepted it"); the
/// containment gate refuses at the cancel call's own span, both verbs
/// report the one diagnostic, and the DS4009 door is unreachable. The
/// legal faces keep running: the payloaded cancel inside a
/// union-returning spawn body answers the join, and the direct aborting
/// cancel keeps its membership proof.
#[test]
fn the_cancel_payload_over_a_non_union_return_refuses_at_the_check_not_the_run() {
    let dir = support::guarded_dir("ds-cli-ds4009-cancel-");
    let refused = dir.join("cancel_scalar_return.ds");
    fs::write(
        &refused,
        concat!(
            "fn go() -> int {\n",
            "  nursery {\n",
            "    spawn {\n",
            "      cancel(5)\n",
            "      0\n",
            "    }.len()\n",
            "  }.len()\n",
            "}\n",
            "fn main() {\n",
            "  println(\"${go()}\")\n",
            "}\n",
        ),
    )
    .expect("the fixture writes");
    for verb in ["check", "run"] {
        let out = ds()
            .arg(verb)
            .arg(&refused)
            .output()
            .expect("the binary runs");
        assert_eq!(out.status.code(), Some(1), "{verb} refuses");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("error[DS2001]")
                && stderr.contains("`int` spells no union")
                && stderr.contains("cancel_scalar_return.ds:4:7"),
            "{verb} reports the gate at the cancel call's own span: {stderr}"
        );
        assert!(
            !stderr.contains("DS4009"),
            "{verb} never reaches the lowering door: {stderr}"
        );
    }

    // The payloaded cancel inside a union-returning spawn body keeps
    // running: the boundary unions the payload out through the return.
    let legal = dir.join("cancel_union_return.ds");
    fs::write(
        &legal,
        concat!(
            "enum my_err { timeout }\n",
            "fn go(b: bool) -> my_err | none {\n",
            "  nursery {\n",
            "    spawn {\n",
            "      if b { cancel(my_err::timeout) }\n",
            "    }\n",
            "  }\n",
            "  none\n",
            "}\n",
            "fn main() {\n",
            "  println(\"${go(false) is none}\")\n",
            "}\n",
        ),
    )
    .expect("the fixture writes");
    let out = ds()
        .arg("run")
        .arg(&legal)
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(0), "the union boundary runs");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "true\n");
}

/// The check/run parity face for the cancel placement: a `cancel` the
/// script entry reaches with no nursery frame above it — at the top level
/// or inside a plain fn the entry calls — checked clean and trapped at run
/// with the never-resumed nursery trap; the placement gate refuses at the
/// cancel call's own span, both verbs report the one diagnostic, and the
/// trap door never surfaces. The legal faces keep running: the joiner's
/// own cancel inside a top-level nursery block refuses beside the gate,
/// and the callee-mediated cancel inside a union-returning nursery owner
/// answers the join.
#[test]
fn the_cancel_outside_a_nursery_refuses_at_the_check_not_the_run() {
    let dir = support::guarded_dir("ds-cli-cancel-placement-");
    let refused = dir.join("cancel_entry_path.ds");
    fs::write(
        &refused,
        concat!(
            "enum my_err { boom }\n",
            "fn h() -> my_err | none {\n",
            "  cancel(my_err::boom)\n",
            "  none\n",
            "}\n",
            "fn main() {\n",
            "  h()\n",
            "}\n",
        ),
    )
    .expect("the fixture writes");
    for verb in ["check", "run"] {
        let out = ds()
            .arg(verb)
            .arg(&refused)
            .output()
            .expect("the binary runs");
        assert_eq!(out.status.code(), Some(1), "{verb} refuses");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("error[DS2064]")
                && stderr.contains("cancel outside a nursery's reach")
                && stderr.contains("cancel_entry_path.ds:3:3"),
            "{verb} reports the gate at the cancel call's own span: {stderr}"
        );
        assert!(
            !stderr.contains("trap:"),
            "{verb} never reaches the never-resumed nursery trap: {stderr}"
        );
    }

    // The nursery block's joiner keeps the entry's own fiber: the block
    // gives the call no boundary to answer, so the gate keeps its reach.
    let joiner = dir.join("cancel_joiner.ds");
    fs::write(
        &joiner,
        "const xs = nursery {\n  cancel(net_err::timeout)\n}\n",
    )
    .expect("the fixture writes");
    for verb in ["check", "run"] {
        let out = ds()
            .arg(verb)
            .arg(&joiner)
            .output()
            .expect("the binary runs");
        assert_eq!(out.status.code(), Some(1), "{verb} refuses");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("error[DS2064]")
                && stderr.contains("cancel outside a nursery's reach")
                && stderr.contains("cancel_joiner.ds:2:3"),
            "{verb} reports the gate at the call's own span: {stderr}"
        );
    }

    // The callee-mediated cancel inside a union-returning nursery owner
    // keeps running: the child's death answers the join, the boundary
    // unions the payload out through the owner's return.
    let legal = dir.join("cancel_entry_path_legal.ds");
    fs::write(
        &legal,
        concat!(
            "enum my_err { boom }\n",
            "fn h() -> my_err | none {\n",
            "  cancel(my_err::boom)\n",
            "  none\n",
            "}\n",
            "fn owner() -> my_err | none {\n",
            "  nursery {\n",
            "    spawn {\n",
            "      h()\n",
            "    }\n",
            "  }\n",
            "  none\n",
            "}\n",
            "fn main() {\n",
            "  match owner() {\n",
            "    none => println(\"clean\")\n",
            "    _ => println(\"cancelled\")\n",
            "  }\n",
            "}\n",
        ),
    )
    .expect("the fixture writes");
    let out = ds()
        .arg("run")
        .arg(&legal)
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(0), "the union boundary runs");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "cancelled\n");
}

/// The check/run parity face for `?` over a plain value: `const y = 5?`
/// at the script boundary checked clean and ran as a silent identity
/// (the operator propagated nothing); the split gate refuses at the
/// `?`'s own span, both verbs report the one diagnostic, and the legal
/// script-boundary propagation — the read family's failure members
/// riding the taxonomy while the success member stays in the binding —
/// keeps running.
#[test]
fn the_try_over_a_plain_operand_refuses_at_the_check_not_the_run() {
    let dir = support::guarded_dir("ds-cli-q-plain-");
    let refused = dir.join("q_plain_operand.ds");
    fs::write(&refused, "const y = 5?\nprintln(\"${y}\")\n").expect("the fixture writes");
    for verb in ["check", "run"] {
        let out = ds()
            .arg(verb)
            .arg(&refused)
            .output()
            .expect("the binary runs");
        assert_eq!(out.status.code(), Some(1), "{verb} refuses");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("error[DS2008]")
                && stderr.contains("`?` on `int` propagates nothing")
                && stderr.contains("q_plain_operand.ds:1:11"),
            "{verb} reports the gate at the `?`'s own span: {stderr}"
        );
    }

    // The legal boundary propagation keeps running: the failure members
    // ride the taxonomy, the success member stays in the binding.
    let legal = dir.join("q_boundary_split.ds");
    fs::write(
        &legal,
        "const t = \"7\".parse_int()?\nprintln(\"n ${t}\")\n",
    )
    .expect("the fixture writes");
    let out = ds()
        .arg("run")
        .arg(&legal)
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(0), "the boundary split runs");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "n 7\n");
}

/// The session faces for the merged-ambient import row: `import
/// @std/io as x` parses and checks clean but binds nothing in the check
/// session (no import graph serves it) — the alias's first use refused
/// DS2004 far from the silent row. The check verb now refuses DS4021 at
/// the row's own span; the run session composes the implicit `@std`
/// graph whose merged surface serves the row, so the same spelling
/// binds there and the qualified call runs — the served row's skip the
/// gate reads through the link pass's own span record.
#[test]
fn the_alias_on_an_unserved_merged_row_refuses_at_the_row_not_the_use() {
    let dir = support::guarded_dir("ds-cli-import-alias-");
    let refused = dir.join("std_alias_row.ds");
    fs::write(
        &refused,
        "import @std/io as x\nfn main() {\n  println(\"hi\")\n}\n",
    )
    .expect("the fixture writes");
    let out = ds()
        .arg("check")
        .arg(&refused)
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(1), "check refuses");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("error[DS4021]")
            && stderr.contains("binds no module")
            && stderr.contains("std_alias_row.ds:1:1"),
        "check reports the refusal at the import row's own span: {stderr}"
    );

    // The served session binds the alias: the run verb's implicit `@std`
    // graph serves the row, and the qualified call keeps running.
    let out = ds()
        .arg("run")
        .arg(&refused)
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(0), "the served session runs");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "hi\n");

    // The plain merged row keeps running everywhere: the ambient names
    // resolve bare, no alias needed.
    let legal = dir.join("std_plain_row.ds");
    fs::write(
        &legal,
        "import @std/io\nfn main() {\n  println(\"plain\")\n}\n",
    )
    .expect("the fixture writes");
    for verb in ["check", "run"] {
        let out = ds()
            .arg(verb)
            .arg(&legal)
            .output()
            .expect("the binary runs");
        assert_eq!(
            out.status.code(),
            Some(0),
            "{verb} keeps the plain row legal"
        );
    }
    let out = ds()
        .arg("run")
        .arg(&legal)
        .output()
        .expect("the binary runs");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "plain\n");
}
/// The r2 check/run parity faces: six checker-clean constructs refused
/// DS4009 at run ("the checker accepted it"); each gate now refuses at
/// the check verb, both verbs report the one diagnostic at the
/// construct's own span, and the DS4009 door is unreachable. The valid
/// faces keep running — the case constructor's named payload, the
/// unsuffixed literal, the direct union equality, the const alias over
/// the box's copied-out answer, and the scalar tuple.
#[test]
fn the_checker_clean_ds4009_seams_refuse_at_the_check() {
    let dir = support::guarded_dir("ds-cli-ds4009-r2-");
    let faces: [(&str, &str, &str); 6] =
        [
            (
                "suffixed_literal.ds",
                "fn probe() -> int {\n  const x = 42u32\n  0\n}\nfn main() -> int { probe() }\n",
                "a `u32` width suffix is outside the runtime contract",
            ),
            (
                "named_args.ds",
                "fn add(a: int, b: int) -> int {\n  a + b\n}\nfn main() -> int {\n  add(a: 1, b: \
                 2)\n  0\n}\n",
                "named arguments fill an enum case's payload only",
            ),
            (
                "tuple_union.ds",
                "fn probe(maybe: int | none) -> int {\n  match (1, maybe) {\n    (1, n) => \
                 n.unwrap_or(0),\n    (_, _) => 0,\n  }\n}\nfn main() -> int { probe(5) }\n",
                "spans several members; the product distributes into several tuple atoms",
            ),
            (
                "union_list_eq.ds",
                "fn probe(xs: list[int | none], ys: list[int | none]) -> bool {\n  xs == \
                 ys\n}\nfn main() -> int {\n  if probe([1, none], [1, none]) { 1 } else { 0 }\n}\n",
                "carries no content equality",
            ),
            (
                "generic_fn_value.ds",
                "fn id[t](x: t) -> t {\n  x\n}\nfn probe() -> int {\n  const g = id\n  7\n}\nfn \
                 main() -> int { probe() }\n",
                "its value carries no instantiation and stages no callable word",
            ),
            (
                "box_borrow_var.ds",
                concat!(
                    "struct freed: ~Copyable {\n  id: int\n  deinit { println(\"free \
                     ${self.id}\") }\n}\n",
                    "fn main() -> int {\n  const b = box[freed](freed { id: 3 })\n  var v = \
                     b.get()\n",
                    "  println(\"read ${v.id}\")\n  0\n}\n",
                ),
                "the box's copied-out answer is a borrow",
            ),
        ];
    for (name, source, marker) in faces {
        let refused = dir.join(name);
        fs::write(&refused, source).expect("the fixture writes");
        for verb in ["check", "run"] {
            let out = ds()
                .arg(verb)
                .arg(&refused)
                .output()
                .expect("the binary runs");
            assert_eq!(out.status.code(), Some(1), "{verb} refuses {name}");
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(
                stderr.contains("error[DS2001]") || stderr.contains("error[DS3005]"),
                "{verb} reports the gate for {name}: {stderr}"
            );
            assert!(
                stderr.contains(marker),
                "{verb} names the seam for {name}: {stderr}"
            );
            assert!(
                !stderr.contains("DS4009"),
                "{verb} never reaches the lowering door for {name}: {stderr}"
            );
        }
    }

    // The working faces keep running: the case constructor's named
    // payload, the unsuffixed literal with the explicit bridge, the
    // direct union equality, the scalar tuple, and the const alias over
    // the box's copied-out answer.
    let keepers: [(&str, &str, &str); 5] = [
        (
            "case_named.ds",
            concat!(
                "enum shape { dot { x: int }, ring { r: int } }\n",
                "fn main() -> int {\n",
                "  const s = shape::dot(x: 3)\n",
                "  if s is shape::dot { println(\"dot\") }\n",
                "  0\n",
                "}\n",
            ),
            "dot",
        ),
        (
            "unsuffixed.ds",
            "fn main() -> int {\n  const x = 42\n  println(\"${int_of_u32(u32.of(x))}\")\n  0\n}\n",
            "42",
        ),
        (
            "direct_union_eq.ds",
            concat!(
                "fn probe(a: int | none, b: int | none) -> bool {\n  a == b\n}\n",
                "fn main() -> int {\n  if probe(1, none) { 1 } else { 0 }\n}\n",
            ),
            "",
        ),
        (
            "scalar_tuple.ds",
            "fn main() -> int {\n  const t = (1, \"a\")\n  println(\"${t}\")\n  0\n}\n",
            "(1, \"a\")",
        ),
        (
            "box_const_alias.ds",
            concat!(
                "struct freed: ~Copyable {\n  id: int\n  deinit { println(\"free ${self.id}\") \
                 }\n}\n",
                "fn main() -> int {\n  const b = box[freed](freed { id: 3 })\n  const v = \
                 b.get()\n",
                "  println(\"read ${v.id}\")\n  0\n}\n",
            ),
            "read 3",
        ),
    ];
    for (name, source, expected) in keepers {
        let kept = dir.join(name);
        fs::write(&kept, source).expect("the fixture writes");
        let out = ds()
            .arg("run")
            .arg(&kept)
            .output()
            .expect("the binary runs");
        assert_eq!(
            out.status.code(),
            Some(0),
            "{name} runs: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        if !expected.is_empty() {
            assert!(
                String::from_utf8_lossy(&out.stdout).contains(expected),
                "{name} answers its line: {}",
                String::from_utf8_lossy(&out.stdout)
            );
        }
    }
}

/// The bareless-struct face: the impl over the brace-less bodiless form
/// and the construction over it refused DS4009 at lowering, the
/// producer's own run included; the check verb refuses at each door's
/// own span, and the empty-brace form keeps its impl and its dispatch.
#[test]
fn the_bareless_struct_impl_and_construction_refuse_at_the_check() {
    let dir = support::guarded_dir("ds-cli-bareless-struct-");
    let impl_face = dir.join("bareless_impl.ds");
    fs::write(
        &impl_face,
        concat!(
            "pub struct bare_tag\n",
            "pub trait marked {\n  fn mark(self) -> string\n}\n",
            "impl marked for bare_tag {\n  fn mark(self) -> string { \"bare\" }\n}\n",
            "fn main() -> int {\n  const t = bare_tag { }\n  println(t.mark())\n  0\n}\n",
        ),
    )
    .expect("the fixture writes");
    for verb in ["check", "run"] {
        let out = ds()
            .arg(verb)
            .arg(&impl_face)
            .output()
            .expect("the binary runs");
        assert_eq!(
            out.status.code(),
            Some(1),
            "{verb} refuses the bareless impl"
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("error[DS2001]") && stderr.contains("carries no value layout"),
            "{verb} names the layout-less struct: {stderr}"
        );
        assert!(
            !stderr.contains("DS4009"),
            "{verb} never reaches the lowering door: {stderr}"
        );
    }

    // The empty-brace form lowers and dispatches.
    let empty_brace = dir.join("empty_brace_impl.ds");
    fs::write(
        &empty_brace,
        concat!(
            "struct bare_tag { }\n",
            "trait marked {\n  fn mark(self) -> string\n}\n",
            "impl marked for bare_tag {\n  fn mark(self) -> string { \"bare\" }\n}\n",
            "fn main() -> int {\n  const t = bare_tag { }\n  println(t.mark())\n  0\n}\n",
        ),
    )
    .expect("the fixture writes");
    let out = ds()
        .arg("run")
        .arg(&empty_brace)
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(0), "the empty-brace impl runs");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "bare\n");
}

/// The check/run parity face of the claiming-element read: `list.get`
/// over a deinit-carrying element checked clean and trapped DS4009 at
/// run ("the checker accepted it"); the read gate refuses at the
/// check's own span, both verbs report the one diagnostic, and the
/// lowering door is unreachable. A `~Copyable` element without a
/// `deinit` body carries no hook, so its read keeps running.
#[test]
fn the_claiming_element_read_refuses_at_the_check_not_the_run() {
    let dir = support::guarded_dir("ds-cli-ds3009-parity-");
    let refused = dir.join("list_get_claiming_element.ds");
    fs::write(
        &refused,
        concat!(
            "struct res: ~Copyable {\n",
            "  id: int\n",
            "  deinit { println(\"free ${self.id}\") }\n",
            "}\n",
            "fn probe() -> int {\n",
            "  var xs = list[res]()\n",
            "  xs.push(res { id: 1 })\n",
            "  const cell = xs.get(0)\n",
            "  cell.ok((r: res) => r.id).err((_) => 0)\n",
            "  0\n",
            "}\n",
            "fn main() -> int {\n",
            "  probe()\n",
            "}\n",
        ),
    )
    .expect("the fixture writes");
    for verb in ["check", "run"] {
        let out = ds()
            .arg(verb)
            .arg(&refused)
            .output()
            .expect("the binary runs");
        assert_eq!(out.status.code(), Some(1), "{verb} refuses");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("error[DS3009]")
                && stderr
                    .contains("the checked read takes its `res` element out of the collection")
                && stderr.contains("list_get_claiming_element.ds:8:16"),
            "{verb} reports the gate at the call's own span: {stderr}"
        );
        assert!(
            !stderr.contains("DS4009"),
            "{verb} never reaches the lowering door: {stderr}"
        );
    }

    // The claimless element keeps running: a `~Copyable` struct without
    // a `deinit` body rides the checked read as a plain value.
    let legal = dir.join("list_get_nodeinit_element.ds");
    fs::write(
        &legal,
        concat!(
            "struct res: ~Copyable {\n  id: int\n}\n",
            "fn probe() -> int {\n",
            "  var xs = list[res]()\n",
            "  xs.push(res { id: 1 })\n",
            "  const cell = xs.get(0)\n",
            "  const out = cell.ok((r: res) => r.id).err((_) => 0)\n",
            "  println(\"read ${out}\")\n",
            "  0\n",
            "}\n",
            "fn main() -> int {\n",
            "  probe()\n",
            "}\n",
        ),
    )
    .expect("the fixture writes");
    let out = ds()
        .arg("run")
        .arg(&legal)
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(0), "the claimless read runs");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "read 1\n");
}

#[test]
fn the_spawn_capture_moves_the_claim_into_the_childs_frame() {
    // the capture hands the value to the child: the captured file handle
    // stays open through the child's write, the string-carrying resource
    // reads whole, and each hook fires when the child's own frame dies —
    // before the join reports, never at the hand-off
    run_golden_scratching(
        "claims_spawn_capture_hooks.ds",
        concat!(
            "child write ok\n",
            "file holds child-wrote\n",
            "child reads child-owns-this\n",
            "deinit 9 (child-owns-this)\n",
            "joined\n",
        ),
        &[],
    );
}

#[test]
fn the_spawn_capture_hooks_fire_the_same_under_the_multithread_executor() {
    run_golden_scratching(
        "claims_spawn_capture_hooks.ds",
        concat!(
            "child write ok\n",
            "file holds child-wrote\n",
            "child reads child-owns-this\n",
            "deinit 9 (child-owns-this)\n",
            "joined\n",
        ),
        &["--multithread-executor"],
    );
}
