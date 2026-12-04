//! Wall-clock harness of the checking path's front end: the conformance
//! corpus files parsed (ambient plus corpus) and then run through
//! `linearity::check` (the full analyze pipeline plus the affine pass) as
//! one parse entry and one check entry per file, so neither half hides the
//! other. The parse entry times the whole registry build and both parses;
//! the check entry hoists that parse into untimed setup and times only the
//! analyze pass, whose diagnostic count is pinned by the first setup check
//! and asserted on every timed run. The corpus set and ambients mirror the
//! conformance gate so the measured work is the gate's work; run with
//! `cargo bench -p ds-check --bench check_perf` and filter by file or half.

use ds_check::linearity::check;
use ds_diag::Files;
use ds_parse::parse;

const TYPES_AMBIENT: &str = concat!(
    "tag int\n",
    "tag float\n",
    "tag string\n",
    "tag bool\n",
    "trait Copyable { }\n",
    "struct list[t]\n",
    "struct map[k, v]\n",
    "extern fn read_file (path: string) -> string | io_err\n",
    "extern fn parse_json (text: string) -> json | io_err\n",
    "extern fn str[t] (v: t) -> string\n",
    "extern fn log (msg: string) -> ()\n",
    "extern fn default_config () -> config\n",
    "extern fn get[k, v] (m: map[k, v], key: k) -> v | none\n",
);

const LINEARITY_AMBIENT: &str = concat!(
    "tag int\n",
    "tag char\n",
    "tag bool\n",
    "tag string\n",
    "type u32 = int\n",
    "trait Copyable { }\n",
    "struct bytes: ~Copyable { len: int }\n",
    "struct list[t]\n",
    "extern fn open (path: string) -> file\n",
    "extern fn close (fd: raw_fd) -> ()\n",
    "extern fn read_exact (f: mut file, n: int) -> bytes\n",
    "extern fn to_u32_le (b: move bytes) -> u32\n",
    "extern fn str_split (s: string, sep: char) -> list[string]\n",
    "extern fn list_map[t, r] (xs: list[t], f: fn(t) -> r) -> list[r]\n",
    "extern fn list_collect[r] (xs: list[r]) -> list[r]\n",
    "extern fn coll_len[t] (xs: t) -> int\n",
);

const LINEARITY_NEG_AMBIENT: &str = concat!("tag int\n", "tag string\n", "trait Copyable { }\n",);

const SWEEP_AMBIENT: &str = concat!(
    "tag int\n",
    "tag float\n",
    "tag string\n",
    "tag bool\n",
    "tag char\n",
    "trait Copyable { }\n",
    "struct list[t]\n",
    "struct map[k, v]\n",
);

const GENERICS_AMBIENT: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag bool\n",
    "trait Copyable { }\n",
    "struct list[t]\n",
    "extern fn list_cons[t] (x: t, xs: list[t]) -> list[t]\n",
    "extern fn list_first[t] (xs: list[t]) -> t?\n",
    "extern fn list_tail[t] (xs: list[t]) -> list[t]\n",
    "extern fn list_join (parts: list[string], sep: string) -> string\n",
    "extern fn list_map[t, r] (xs: list[t], f: fn(t) -> r) -> list[r]\n",
    "extern fn str[t] (v: t) -> string\n",
);

const PATTERN_DISPATCH_AMBIENT: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag bool\n",
    "trait Copyable { }\n",
    "extern fn read_file (path: string) -> string | io_error\n",
    "extern fn println (msg: string) -> ()\n",
);

const TUPLES_AMBIENT: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag bool\n",
    "trait Copyable { }\n",
    "struct list[t]\n",
    "extern fn list_len[t] (xs: list[t]) -> int\n",
);

const CLOSURES_AMBIENT: &str = concat!("tag int\n", "tag string\n", "trait Copyable { }\n");

const LISTS_AMBIENT: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag bool\n",
    "trait Copyable { }\n",
    "struct list[t]\n",
    "extern fn list_len[t] (xs: list[t]) -> int\n",
    "extern fn list_concat[t] (a: list[t], b: list[t]) -> list[t]\n",
    "extern fn println (msg: string) -> ()\n",
    "impl[t] list[t] {\n",
    "  fn get (self, i: int) -> t | none\n",
    "  fn push (mut self, x: t) -> list[t]\n",
    "}\n",
);

const MAPS_AMBIENT: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag bool\n",
    "trait Copyable { }\n",
    "struct map[k, v]\n",
    "struct list[t]\n",
    "extern fn map_len[k, v] (m: map[k, v]) -> int\n",
    "extern fn coll_len[t] (xs: t) -> int\n",
    "impl[k, v] map[k, v] {\n",
    "  fn get (self, key: k) -> v | none\n",
    "  fn set (mut self, key: k, value: v) -> map[k, v]\n",
    "  fn keys (self) -> list[k]\n",
    "}\n",
);

const EXTRACTION_AMBIENT: &str = concat!(
    "tag int\n",
    "tag string\n",
    "tag bool\n",
    "tag char\n",
    "trait Copyable { }\n",
    "struct list[t]\n",
    "struct map[k, v]\n",
    "extern fn println (msg: string) -> ()\n",
    "extern fn unwrap_or[t] (x: t?, y: t) -> t\n",
    "extern fn unwrap_or_else[t] (x: t?, f: fn() -> t) -> t\n",
    "extern fn ok_or[t, e] (x: t?, err: e) -> t | e\n",
    "extern fn map_err[t, e, e2] (x: t | e, f: fn(e) -> e2) -> t | e2\n",
    "impl[t] list[t] {\n",
    "  fn get (self, i: int) -> t | none\n",
    "}\n",
    "impl[k, v] map[k, v] {\n",
    "  fn get (self, key: k) -> v | none\n",
    "}\n",
);

/// One corpus file plus its ambient source: the pair both halves run over.
#[derive(Clone)]
struct Fixture {
    name: &'static str,
    ambient: &'static str,
    source: String,
}

/// Parses one file's ambient and source into a fresh registry: the parse
/// half of a round, and the untimed setup of the check half.
fn parse_round(name: &str, ambient: &str, source: &str) -> (Files, Vec<ds_parse::Ast>) {
    let mut files = Files::new();
    let amb = files.add_source("ambient.ds", ambient);
    let cor = files.add_source("corpus.ds", source);
    let asts = [
        parse(&files, amb).unwrap_or_else(|d| panic!("{name} ambient: {d:?}")),
        parse(&files, cor).unwrap_or_else(|d| panic!("{name} corpus: {d:?}")),
    ];
    (files, asts.into())
}

fn fixtures() -> Vec<Fixture> {
    let corpus: &[(&str, &str)] = &[
        ("types_hybrid.ds", TYPES_AMBIENT),
        ("pattern_dispatch.ds", PATTERN_DISPATCH_AMBIENT),
        ("linearity_modes_rc.ds", LINEARITY_AMBIENT),
        ("linearity_negative.ds", LINEARITY_NEG_AMBIENT),
        ("effects_nursery.ds", SWEEP_AMBIENT),
        ("lists_surface.ds", LISTS_AMBIENT),
        ("tuples_surface.ds", TUPLES_AMBIENT),
        ("library/syntax_ts_heart.ds", SWEEP_AMBIENT),
        ("generics_coherent_traits.ds", GENERICS_AMBIENT),
        ("modules_hash_core.ds", SWEEP_AMBIENT),
        ("maps_surface.ds", MAPS_AMBIENT),
        ("extraction_family.ds", EXTRACTION_AMBIENT),
        ("closures_surface.ds", CLOSURES_AMBIENT),
    ];
    let root = ds_corpus_path::dir();
    corpus
        .iter()
        .map(|&(name, ambient)| Fixture {
            name,
            ambient,
            source: std::fs::read_to_string(root.join(name))
                .unwrap_or_else(|err| panic!("{name} reads: {err}")),
        })
        .collect()
}

fn main() {
    let mut registry = tourbillon::RegistryBuilder::new();
    for fixture in fixtures() {
        let name = fixture.name;
        // The parse entry's whole body is the measurement: the registry
        // build plus both parses, the front end's own entry cost.
        let parse_fixture = fixture.clone();
        registry = registry.bench(
            tourbillon::bench_fn(&format!("check_perf/parse/{name}"), move || {
                let (files, asts) = parse_round(
                    parse_fixture.name,
                    parse_fixture.ambient,
                    &parse_fixture.source,
                );
                std::hint::black_box((files, asts));
            })
            .group(["check_perf"]),
        );
        // The check entry's setup parses once untimed and pins the
        // diagnostic count the timed check must reproduce, so the timing
        // only ever covers the same work.
        registry = registry.bench(
            tourbillon::bench_with_setup(
                &format!("check_perf/check/{name}"),
                move || {
                    let (files, asts) = parse_round(fixture.name, fixture.ambient, &fixture.source);
                    let (checked, _) = check(&files, &asts);
                    (files, asts, checked.diags.len())
                },
                move |(files, asts, diags)| {
                    let (checked, _) = check(files, asts);
                    assert_eq!(
                        checked.diags.len(),
                        *diags,
                        "{name}: the diagnostic count drifted"
                    );
                },
            )
            .group(["check_perf"]),
        );
    }
    tourbillon::main_with(registry);
}
