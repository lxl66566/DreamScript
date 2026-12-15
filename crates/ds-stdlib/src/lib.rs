//! The DreamScript stdlib ambient: the checked-declaration layer that
//! makes corpus sources check clean as-is. The runtime half of the
//! stdlib is the ds-vm `builtin` native core (pure primitives, in every
//! VM) plus the world surface served through the platform handler the
//! host installs behind the platform declaration — with the
//! ds-source `@std` package layer beside it (the library-boundary
//! un-merge: the members that migrated out of the ambient live in
//! [`STD_MEMBERS_SOURCE`], the merged [`AMBIENT_SOURCE`] composing them
//! back for every registration that does not declare the dep); this
//! crate is the static half — the vocabulary a `ds check` package
//! receives before the user's sources, so a corpus file needs no
//! hand-written ambient package member.
//!
//! # Shape
//!
//! The ambient is data, three halves:
//!
//! * [`ambient_blob`]: the precompiled expanded tree of the source member (the derive expansion
//!   runs at artifact build time), behind the `ast-serde` feature — a checked-in postcard artifact
//!   the cold-start seams decode in place of parsing the member (a pure cache: every seam falls
//!   back to the fresh parse on any artifact miss).
//!
//! * [`AMBIENT_SOURCE`]: one package member's text. The `ds check` driver registers it as a file
//!   before the user's files (`--no-ambient` turns it off), and the standard pipeline declares it —
//!   parse, resolve, the declaration tables, the bidirectional check. A file that redeclares an
//!   ambient name in the same namespace is a duplicate-definition error, so self-contained packages
//!   check with `--no-ambient`.
//! * [`declared_rows`]: the [`ds_check::DeclaredRows`] table of the ambient functions — the
//!   effect-row surface v1 has no syntax for. The rows enter through the ds-query database's
//!   ambient-rows seam and are a lower bound on the computed row.
//! * [`world_caps`]: the world functions' capability attribution, read beside the rows — the
//!   ambient's `platform "std" provides <...>` declaration licenses per capability.
//! * [`AMBIENT_SOURCE`] carries the platform declaration itself: the ambient names the default
//!   platform `std` with every capability, so a package including it is checked against the
//!   platform the `ds` CLI provides.
//!
//! # Scope
//!
//! The surface is the corpus's assumed stdlib: the ambient
//! vocabulary plus the comptime reflection vocabulary
//! (the `field` record struct and the `fields`/`type_name` builtins the
//! evaluator's fenced VM serves). Deliberately out of scope: the `os`
//! build target and the `c` FFI namespace with `extern fn` C
//! declarations. A use of an out-of-scope name is the corpus's own
//! staged noise, never an ambient error.
//!
//! # Two-namespace consequences
//!
//! The package namespace is two — types and values — so the
//! ambient's `struct map[k, v]` and the list-transform function
//! `fn map[t, r]` coexist: brace and type positions resolve the struct,
//! the dot position resolves the function. Consequences that remain:
//!
//! * The file face is ambient-owned (the package-owned-types round): the `file_handle` struct
//!   (named apart from the corpus files' own `file` declarations) with the `open_file`/
//!   `read_raw`/`close_raw` externs and the ds-source `read_exact`/`close_file` handlers over it,
//!   its deinit closing the handle; `read_exact` answers `bytes | io_err` (the `bytes` collection's
//!   runtime kind: one immutable byte string behind one Ref word, constructed through `bytes_of`
//!   over `list[byte]`, read through `len`/`byte_at`/`byte_list`), while `open_file` keeps the
//!   total spelling because a deinit-carrying union member refuses. The net face rides the same
//!   ownership: the `net_handle` struct with `net_connect` answering it, the ds-source
//!   `send`/`recv`/`close_conn` handlers reading its id word out to the raw `net_send`/`net_recv`/
//!   `net_close` externs, the deinit closing the connection, and `net_close` total and idempotent
//!   for the deinit pairing. The json face (`json`, `parse_json`, `to_json`, the typed readers) is
//!   the @std package's own source (json.ds), composed back after the core for every composing
//!   reading and into the @std bundle's core member; the pure string operations and the zero-copy
//!   view sit on the scalar tiers' member tier in the core itself, so no composed face remains
//!   beside the json one. The failure taxonomy, by contrast, is ambient-owned (`io_err`, `net_err`,
//!   `parse_err` — the discriminants the platform natives answer), so the fallible reads
//!   (`read_file`, `parse_int`, the file face's reads) return real success unions.
//! * `max`/`min` are the int and float member pairs beside the ord-routed generic free pair in the
//!   ambient core, so every registration carries them. Likewise `u32` is a distinct atom
//!   (mixed-width arithmetic is the corpus's staged noise).
//! * Every extern names a callee the lowering answers; the dead declarations (declared externs
//!   whose callee no native or rule answered — `get`, `log`, `close`, `to_u32_le`, `read_config`,
//!   `default_config`, `load_rows`, `fetch`, `consume`, `die`) are gone, so their uses are unknown
//!   names at the checker.

#![warn(missing_docs)]

use std::sync::LazyLock;

use ds_check::{DeclaredRows, Effect, EffectRow, WorldCaps};
use ds_mod::Hash128;

#[cfg(feature = "ast-serde")]
pub mod ambient_blob;
#[cfg(feature = "ast-serde")]
pub mod ambient_dsi;
#[cfg(feature = "ast-serde")]
pub mod std_blob;
#[cfg(feature = "ast-serde")]
pub mod std_dsi;
#[cfg(feature = "ast-serde")]
pub use ambient_blob::{AmbientBlobError, ambient_ast, ambient_source_hash};
#[cfg(feature = "ast-serde")]
pub use ambient_dsi::{ambient_dsi, ambient_effect_names, ambient_linearity};
#[cfg(feature = "ast-serde")]
pub use ds_dsi::{PrefixDsiError, ServedPrefix};
#[cfg(feature = "ast-serde")]
pub use std_blob::{StdBlobError, std_asts};
#[cfg(feature = "ast-serde")]
pub use std_dsi::{std_dsi, std_dsi_bytes, std_effect_names, std_linearity};

mod artifact_identity;
pub use artifact_identity::artifact_identity;

mod std_identity;
pub use std_identity::{STD_MEMBER_IDENTITY, STD_PACKAGE_VERSION};

/// The world-capability attribution, built once per process.
static WORLD_CAPS: LazyLock<WorldCaps> = LazyLock::new(|| {
    WorldCaps::new()
        .with("println", "console")
        .with("print", "console")
        .with("read_file", "fsys")
        .with("write_file", "fsys")
        .with("file_exists", "fsys")
        .with("fs_list", "fsys")
        .with("file_size", "fsys")
        .with("mkdir", "fsys")
        .with("remove", "fsys")
        .with("fs_sep", "fsys")
        .with("fs_is_dir", "fsys")
        .with("fs_rename", "fsys")
        .with("fs_cwd", "fsys")
        .with("net_connect", "net")
        .with("net_send", "net")
        .with("net_recv", "net")
        .with("net_send_raw", "net")
        .with("net_recv_raw", "net")
        .with("net_close", "net")
        .with("net_listen", "net")
        .with("net_accept", "net")
        .with("net_listener_close", "net")
        .with("net_local_addr", "net")
        .with("net_accept_tls", "net")
        .with("http_get", "net")
        .with("open_file", "fsys")
        .with("open_write", "fsys")
        .with("read_raw", "fsys")
        .with("write_raw", "fsys")
        .with("flush_raw", "fsys")
        .with("seek_raw", "fsys")
        .with("close_raw", "fsys")
        .with("time", "time")
        .with("mono", "time")
        .with("sleep", "time")
        .with("timeout", "time")
        .with("utc_offset", "time")
        .with("eprintln", "console")
        .with("eprint", "console")
        .with("read_line", "console")
        .with("args", "proc")
        .with("env", "proc")
        .with("proc_run", "proc")
        .with("proc_spawn", "proc")
        .with("proc_write", "proc")
        .with("proc_read", "proc")
        .with("proc_wait", "proc")
        .with("proc_close", "proc")
        .with("proc_close_in", "proc")
        .with("proc_read_err", "proc")
        .with("proc_try_wait", "proc")
        .with("exit", "proc")
});

/// The ambient functions' world-capability attribution: the
/// platform surface each world-touching function belongs to, read by the
/// effects pass beside [`declared_rows`] — the platform declaration's
/// provides list licenses per capability, so `fsys` usage under a
/// console-only platform is a check error. Every world-row name absent
/// here is an unattributed world touch, which licenses on any
/// world-bearing platform.
///
/// * `console`: the printing pair, the stderr twins, and the stdin read.
/// * `fsys`: the file readers, writers, the path round (`mkdir`, `remove`), the path facts
///   (`fs_sep`, `fs_is_dir`, `fs_rename`, `fs_cwd`), and the handle face (`open_file`, `read_raw`,
///   `close_raw`).
/// * `net`: the TCP surface, its linear handle face (`net_connect` answering `net_handle`, the
///   ds-source `send`/`recv`/`close_conn` handlers over it), the server half (`net_listen`
///   answering the `net_listener` handle with the ds-source `accept`/`close_listener` handlers over
///   it, its `net_local_addr` report, and the `net_accept_tls` upgrade), and `http_get`.
/// * `time`: the clock pair (`time` the wall clock, `mono` the monotonic read), the parking
///   `sleep`, the timer race (`timeout`, its racer parked on the deadline wheel), and the datetime
///   face's local offset read (`utc_offset`).
/// * `proc`: the CLI process surface — string argv, the environment read, process spawn (the piped
///   capture half answering the linear `proc_handle` over the idempotent `proc_close` seam, its
///   write, read, wait, and try-wait rows), and the deliberate-status `exit(code)` row.
///
/// The table is built on first read and shared: a consumer that must own
/// one clones it.
#[must_use]
pub fn world_caps() -> &'static WorldCaps {
    &WORLD_CAPS
}

/// The ambient package member's file name, for diagnostics that address it.
pub const AMBIENT_FILE: &str = "std/ambient.ds";

/// The shrunk ambient core's text: the compiler-required face plus every
/// member the library-boundary un-merge has not migrated yet. A package
/// compile whose graph resolved the reserved `@std` package registers
/// this text as its ambient, so the migrated members bind through the
/// linked surface alone; every entry session — the run path, `ds
/// check`, the REPL, and the LSP alike — composes the merged
/// [`AMBIENT_SOURCE`], and an undeclaring registration serves the same
/// merged text.
pub const AMBIENT_CORE_SOURCE: &str = include_str!("ambient.ds");

/// The migrated `@std` members' file name inside the default package:
/// the un-merge's first members' home (the demo face that migrated here
/// first left the file, its dependents re-seated on their own
/// declarations; the file currently declares nothing).
pub const STD_MEMBERS_FILE: &str = "std/std_members.ds";

/// The migrated `@std` members' text: the data-shaped declarations that
/// left the ambient core and live in the reserved package's own ds
/// source. A declaring graph's compile binds them through the linked
/// surface alone; every entry session composes the same text back as
/// part of the merged ambient (ambient data values never lower, so the
/// composition stays a declarations-only namespace).
pub const STD_MEMBERS_SOURCE: &str = include_str!("std_members.ds");

/// The `@std` bodied members' file name inside the default package: the
/// migrated declarations whose bodies are plain ds source over
/// word-shaped atoms — the list pair (`enumerate`/`zip`) the
/// FP surface round, and the seeded
/// PRNG family (`rand`/`rand_next`/`rand_seed`, splitmix64) the
/// scarcity audit's first std gap — the later bodied migrations' home.
pub const BODIED_FILE: &str = "std/bodied.ds";

/// The `@std` bodied members' text: the shape a linked call surface
/// binds and the one every entry session composes back inside the
/// merged ambient (the bodies lower as ambient bodies, keeping the
/// bare spellings resolving and running for every entry script
/// session).
pub const BODIED_SOURCE: &str = include_str!("bodied.ds");

/// The `@std` json face's file name: the typed value family over the
/// JSON grammar with its parser, serializer, and the typed readers and
/// writers the json derive walks consume. The face rides composed into
/// the @std bundle's core member (the collection seams it calls are the
/// core's own private externs at their pinned positions, so the face's
/// free seam calls must stay same-file with them), not as the bundle's
/// own member file.
pub const JSON_FILE: &str = "std/json.ds";

/// The `@std` json face's text: the ds source that lived at the ambient
/// core's tail, now the reserved package's own source. The merged
/// composition folds it back (the bare spellings and the derive walks
/// stay load-bearing), so the migration is invisible to every
/// undeclaring and entry-session registration while a declaring graph
/// binds the face through the linked surface alone.
pub const JSON_SOURCE: &str = include_str!("json.ds");

/// The @std serialization driver face's file name: the two traits every
/// format driver implements over its document type. Rides as the
/// bundle's own member and composes into the merged ambient (a tail
/// append — the mint order of existing declarations stays untouched);
/// the value-tier face the derivation routes through is
/// ambient-declared (`encodes`/`decodes`).
pub const CODEC_FILE: &str = "std/codec.ds";

/// The @std serialization driver face's text: the `encoder`/`decoder`
/// driver traits, json the first implementor (its impls in the json
/// member's own source).
pub const CODEC_SOURCE: &str = include_str!("codec.ds");

/// The @std datetime face's file name: the calendar over unix seconds
/// — the pure civil-from-days walk over the proleptic Gregorian rules,
/// the local composition over the ambient's `utc_offset` op, and the
/// fixed-shape ISO spelling. Rides as the bundle's own member and
/// composes into the merged ambient (a tail append — the mint
/// order of existing declarations stays untouched).
pub const DATETIME_FILE: &str = "std/datetime.ds";

/// The @std datetime face's text: the face both the linked surface
/// binds and the merged ambient composes back, its only world touch
/// the ambient-declared `utc_offset` extern.
pub const DATETIME_SOURCE: &str = include_str!("datetime.ds");

/// The @std error-box face's file name: the application boundary's
/// open error box — one tag over the boxed payload and a message, the
/// explicit conversion the boundary enters. Rides as the bundle's own
/// member and composes last in both ambient readings (a tail append —
/// the mint order of existing declarations stays untouched).
pub const ERROR_FILE: &str = "std/error.ds";

/// The @std error-box face's text: the `any_err` payload set over the
/// failure taxonomy's aliases, the `box_err` tag, and the
/// `box_err.of` conversion on the box type's own static tier.
pub const ERROR_SOURCE: &str = include_str!("error.ds");

/// The @std http face's file name: the HTTP/1.1 server over the net
/// face — the parsed `http_req`, the handler's `http_resp` answer (the
/// client face's own response record), the `serve` accept-and-fan-out
/// loop with keep-alive and the idle deadline, and the percent-decode
/// and status-text helpers. Rides as the bundle's own member and
/// composes into the merged ambient (a tail append — the mint order
/// of existing declarations stays untouched).
pub const HTTP_FILE: &str = "std/http.ds";

/// The @std http face's text: the face both the linked surface binds
/// and the merged ambient composes back, its world touches the
/// ambient-declared net face's own handlers.
pub const HTTP_SOURCE: &str = include_str!("http.ds");

/// The @std fs face's file name: the path seam over the fsys facts —
/// the string-in/string-out `path_join`/`path_parent`/`path_file_name`
/// members composing over the host's own separator (`fs_sep`), beside
/// the ambient core's `fs_is_dir`/`fs_rename`/`fs_cwd` externs. Rides
/// as the bundle's own member and composes into the merged ambient (a
/// tail append — the mint order of existing declarations stays
/// untouched).
pub const FS_FILE: &str = "std/fs.ds";

/// The @std fs face's text: the face both the linked surface binds and
/// the merged ambient composes back, its world touches the
/// ambient-declared fsys facts.
pub const FS_SOURCE: &str = include_str!("fs.ds");

/// The @std args face's file name: the flag parser over the process
/// arguments — the spec-driven split (`--flag`/`--flag=value`, the
/// short spelling the same key, `--` the terminator, the unknown flag
/// the `args_err` tag) over `args()`'s words. Rides as the bundle's own
/// member and composes into the merged ambient (a tail append — the
/// mint order of existing declarations stays untouched).
pub const ARGS_FILE: &str = "std/args.ds";

/// The @std args face's text: the face both the linked surface binds
/// and the merged ambient composes back, a pure composition over the
/// ambient core's `args()` spelling.
pub const ARGS_SOURCE: &str = include_str!("args.ds");

/// The @std bundle's core member: the shrunk core with the json face
/// composed after it, the bundle's own `std/ambient.ds` — the
/// package's self-contained first member (its own compile registers no
/// ambient, so every name the face resolves must live in the package,
/// and its free seam calls into the core's private collection and
/// string externs must stay same-file).
pub const BUNDLE_CORE_SOURCE: &str =
    concat!(include_str!("ambient.ds"), "\n", include_str!("json.ds"));

/// The ambient package member's text: the stdlib's checked declarations,
/// the one composition every front end registers — the core composed
/// with the migrated @std json face, the members, and the bodied
/// members and module faces after it (the fs face the latest), so the
/// sources are one namespace
/// and every entry session (the run path, `ds check`, the REPL, the
/// LSP) and every undeclaring registration keeps the exact
/// pre-un-merge surface. A declaring graph's package compile registers
/// the shrunk [`AMBIENT_CORE_SOURCE`] instead, the migrated members
/// binding through the linked surface. Register it as a package
/// member before the user's files.
pub const AMBIENT_SOURCE: &str = concat!(
    include_str!("ambient.ds"),
    "\n",
    include_str!("json.ds"),
    "\n",
    include_str!("std_members.ds"),
    "\n",
    include_str!("bodied.ds"),
    "\n",
    include_str!("codec.ds"),
    "\n",
    include_str!("datetime.ds"),
    "\n",
    include_str!("error.ds"),
    "\n",
    include_str!("http.ds"),
    "\n",
    include_str!("fs.ds"),
    "\n",
    include_str!("args.ds")
);

/// The two ambient compositions a registration serves: the one table
/// the shape rule reads. A registration's text names its shape, and
/// every artifact tier keys on [`Self::source`]'s hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmbientShape {
    /// The entry session's and the undeclaring registration's
    /// composition, carrying the migrated members inline.
    Merged,
    /// A declaring package compile's composition: the shrunk core
    /// alone.
    Core,
}

impl AmbientShape {
    /// The composition's source text.
    #[must_use]
    pub fn source(self) -> &'static str {
        match self {
            Self::Merged => AMBIENT_SOURCE,
            Self::Core => AMBIENT_CORE_SOURCE,
        }
    }

    /// The shape one registered ambient text names: exactly one of the
    /// two compositions.
    #[must_use]
    pub fn of(text: &str) -> Option<Self> {
        [Self::Merged, Self::Core]
            .into_iter()
            .find(|shape| shape.source() == text)
    }
}

/// The reserved `@std` package's name in the package namespace: the
/// ds-source package the toolchain installs beside the ambient, never a
/// user package's name (a manifest under it refuses, and the default
/// install answers the name's resolution demands before any store or
/// registry row can).
pub const STD_PACKAGE_NAME: &str = "@std";

/// One public module of the reserved `@std` package: the segment an
/// `@std/<module>` import spells and the member file carrying the
/// module's declarations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StdModule {
    /// The `@std/<module>` spelling's segment.
    pub name: &'static str,
    /// The bundle member carrying the module's declarations.
    pub file: &'static str,
}

/// The reserved package's public modules, in the merged composition's
/// order: the module name is the spelling a caller imports, the file is
/// the bundle member where the module's declarations live. A face
/// composed into another member names that member — `json` rides the
/// core member beside `io` — so an un-merge moves the row, never the
/// spelling. An internal member file name (`ambient`, `bodied`,
/// `std_members`) is never a module spelling, so neither an internal
/// rename nor a member move widens what a caller may import.
pub const STD_MODULES: &[StdModule] = &[
    StdModule {
        name: "io",
        file: AMBIENT_FILE,
    },
    StdModule {
        name: "json",
        file: AMBIENT_FILE,
    },
    StdModule {
        name: "codec",
        file: CODEC_FILE,
    },
    StdModule {
        name: "datetime",
        file: DATETIME_FILE,
    },
    StdModule {
        name: "error",
        file: ERROR_FILE,
    },
    StdModule {
        name: "http",
        file: HTTP_FILE,
    },
    StdModule {
        name: "fs",
        file: FS_FILE,
    },
    StdModule {
        name: "args",
        file: ARGS_FILE,
    },
];

/// The public module one `@std/<module>` import segment names, when the
/// reserved package's table carries it.
#[must_use]
pub fn std_module(segment: &str) -> Option<&'static StdModule> {
    STD_MODULES.iter().find(|module| module.name == segment)
}

/// The `@std/<module>` segment an import declaration spells, when it
/// selects a module: the at-sigil path's second segment under the
/// reserved package's own stem. Another package's member selection
/// (`@lib/helper`) names its member, never a `@std` module.
#[must_use]
pub fn std_module_segment(import: &ds_parse::ImportDecl) -> Option<&str> {
    if !import.path.at_sign {
        return None;
    }
    let stem = import.path.segments.first()?;
    if Some(stem.name.as_str()) != STD_PACKAGE_NAME.strip_prefix('@') {
        return None;
    }
    import
        .path
        .segments
        .get(1)
        .map(|segment| segment.name.as_str())
}

/// The reserved package's module refusals over one merged registration's
/// trees: an `@std/<module>` import segment the public module table does
/// not carry refuses naming that segment. A conditional import the
/// compiler's target excludes contributes nothing. The run path reads
/// the same table through its import surface; the query front ends build
/// no surfaces, so they report these beside their resolve diagnostics.
#[must_use]
pub fn std_module_refusals<T: std::borrow::Borrow<ds_parse::Ast>>(
    asts: &[T],
) -> Vec<ds_diag::Diagnostic> {
    let mut refusals = Vec::new();
    for ast in asts {
        let ast = ast.borrow();
        for block in &ast.blocks {
            for item in &block.items {
                let ds_parse::ItemKind::Import(import) = &item.kind else {
                    continue;
                };
                if !ds_parse::import_cond(import).held() {
                    continue;
                }
                let Some(segment) = std_module_segment(import) else {
                    continue;
                };
                if std_module(segment).is_none() {
                    refusals.push(ds_check::std_module_refusal(import.path.span, segment));
                }
            }
        }
    }
    refusals
}

/// The default `@std` package's bundle: the manifest (`@std` at the
/// toolchain's own version, dependency-free) plus the bundle's core
/// member (the shrunk ambient with the json face composed into it),
/// the codec face, the bodied members' file, and the
/// migrated members' own source — the core beside the members so the
/// package's own compile (which registers no ambient ahead of it)
/// still resolves every name, the members' files the migration home
/// the un-merge grows. A pure function of the tree: two calls
/// build byte-identical bundles, so the store's content addressing
/// holds one row per toolchain.
#[must_use]
pub fn std_package() -> ds_pkg::Package {
    let version = ds_pkg::Version::parse(env!("CARGO_PKG_VERSION"))
        .expect("the toolchain version parses as a package version");
    let manifest = ds_pkg::Manifest {
        name: STD_PACKAGE_NAME.to_owned(),
        version,
        deps: std::collections::BTreeMap::new(),
        artifacts: std::collections::BTreeMap::new(),
    };
    ds_pkg::Package::new(&manifest, [
        (
            AMBIENT_FILE.to_owned(),
            BUNDLE_CORE_SOURCE.as_bytes().to_vec(),
        ),
        (CODEC_FILE.to_owned(), CODEC_SOURCE.as_bytes().to_vec()),
        (
            DATETIME_FILE.to_owned(),
            DATETIME_SOURCE.as_bytes().to_vec(),
        ),
        (ERROR_FILE.to_owned(), ERROR_SOURCE.as_bytes().to_vec()),
        (HTTP_FILE.to_owned(), HTTP_SOURCE.as_bytes().to_vec()),
        (FS_FILE.to_owned(), FS_SOURCE.as_bytes().to_vec()),
        (ARGS_FILE.to_owned(), ARGS_SOURCE.as_bytes().to_vec()),
        (BODIED_FILE.to_owned(), BODIED_SOURCE.as_bytes().to_vec()),
        (
            STD_MEMBERS_FILE.to_owned(),
            STD_MEMBERS_SOURCE.as_bytes().to_vec(),
        ),
    ])
    .expect("the default @std bundle frames")
}

/// The default @std bundle's member identity — the dep hash a dep list
/// records for the reserved package, the generated constant the drift
/// gate pins against [`std_package`]'s own fold so a new bundle member
/// re-keys it in the same edit that adds it. A test seam, not library
/// API.
#[doc(hidden)]
#[must_use]
pub fn std_member_identity() -> Hash128 {
    STD_MEMBER_IDENTITY
}

/// The `@std` bundle's member texts in `std_package` order: the
/// `(path, text)` pairs a declaring graph's compile registers under and
/// the bundle serve family's artifacts are generated over — the
/// registration the blob's trees, the `.dsi` tables, and the lowered
/// dsmod all address.
#[must_use]
pub fn std_member_texts() -> Vec<(String, String)> {
    std_package()
        .members()
        .iter()
        .filter(|(path, _)| path.as_str() != ds_pkg::MANIFEST_MEMBER)
        .map(|(path, bytes)| {
            (
                path.clone(),
                String::from_utf8(bytes.clone()).expect("the bundle members are UTF-8"),
            )
        })
        .collect()
}

/// The checked-in ambient dsmod artifact: a 16-byte
/// artifact-identity header, the std-owned fold [`artifact_identity`]
/// answers, followed by the module bytes the `gen-ambient-dsmod` example
/// writes (the ambient member lowered alone, the `lower_ambient`
/// discipline). Raw bytes only — no feature, no dependency — the
/// serving seam (the CLI run path) validates and decodes them.
pub static AMBIENT_DSMOD: &[u8] = include_bytes!("ambient.dsmod");

/// The checked-in `@std` bundle dsmod artifact: a 16-byte
/// artifact-identity header, the std-owned fold [`artifact_identity`]
/// answers, followed by the module bytes the `gen-std-dsmod` example
/// writes (the bundle's six members lowered as one `@std` module under
/// the member identity, the reserved package's own compile shape). Raw
/// bytes only — no feature, no dependency — the serving seam (the CLI
/// run path) validates and decodes them.
pub static STD_DSMOD: &[u8] = include_bytes!("std.dsmod");

/// The declared rows, built once per process.
static DECLARED_ROWS: LazyLock<DeclaredRows> = LazyLock::new(|| {
    let world = EffectRow::of(Effect::World);
    let error = EffectRow::of(Effect::Error);
    DeclaredRows::new()
        .with("read_file", error | world)
        .with("write_file", error | world)
        .with("file_exists", world)
        .with("fs_list", error | world)
        .with("file_size", error | world)
        .with("mkdir", error | world)
        .with("remove", error | world)
        .with("fs_sep", world)
        .with("fs_is_dir", error | world)
        .with("fs_rename", error | world)
        .with("fs_cwd", error | world)
        .with("net_connect", error | world)
        .with("net_send", error | world)
        .with("net_recv", error | world)
        .with("net_send_raw", error | world)
        .with("net_recv_raw", error | world)
        .with("net_close", world)
        .with("net_listen", error | world)
        .with("net_accept", error | world)
        .with("net_listener_close", world)
        .with("net_local_addr", world)
        .with("net_accept_tls", error | world)
        .with("proc_spawn", error | world)
        .with("proc_write", error | world)
        .with("proc_read", error | world)
        .with("proc_wait", error | world)
        .with("proc_close", world)
        .with("proc_close_in", world)
        .with("proc_read_err", error | world)
        .with("proc_try_wait", world)
        .with("http_get", error | world)
        .with("open_file", error | world)
        .with("open_write", error | world)
        .with("read_raw", error | world)
        .with("write_raw", error | world)
        .with("flush_raw", error | world)
        .with("seek_raw", error | world)
        .with("close_raw", world)
        .with("time", world)
        .with("mono", world)
        .with("sleep", world)
        .with("timeout", world)
        .with("utc_offset", world)
        .with("parse_json", error)
        .with("println", world)
        .with("print", world)
        .with("eprintln", world)
        .with("eprint", world)
        .with("read_line", world)
        .with("args", world)
        .with("env", world)
        .with("proc_run", error | world)
        .with("exit", EffectRow::of(Effect::Trap) | world)
        .with("str_parse_int", error)
        .with("cancel", EffectRow::of(Effect::Cancel))
        // the trap primitive's private spelling (the u32 conversion's
        // seam) and the policy-free abort over it: the rows ride the
        // declared table the same way the host provision's die row rides
        // the session rows
        .with("trap", EffectRow::of(Effect::Trap))
        .with("panic", EffectRow::of(Effect::Trap))
});

/// The ambient functions' declared effect rows — the failure and
/// world capabilities the v1 surface has no syntax for. Applied by name;
/// a declared row is a lower bound on the computed row.
///
/// * `error`: failure handed to the caller — the parse and IO readers.
/// * `world`: the world-touching capability surface — IO, the file and net handle faces (the reads
///   and connects fallible, the idempotent close seams total — `close_raw`, `net_close`,
///   `net_listener_close`, `proc_close`, and `proc_close_in`), the clock (the pair, the parking
///   sleep, the timer race, and the datetime face's local offset read), printing (stdout, stderr,
///   stdin), and the process face (argv, the environment read, process spawn, the piped capture
///   rows).
/// * `cancel`: the nursery's internal effect — `cancel`.
/// * `trap`: the trap primitive's private spelling — the seam the `u32` explicit-call conversion
///   routes its out-of-range failure through, the same row the CLI host's `die` provision declares
///   for its own member and `panic` carries as the policy-free abort; `exit` adds `world` beside
///   it, the deliberate status riding the proc capability's op row.
///
/// Every other ambient function is row-pure: the combinators run their
/// lambdas inside the enclosing definition's extent, which the
/// effects pass already accounts for.
///
/// The table is built on first read and shared: a consumer that must own
/// one clones it.
#[must_use]
pub fn declared_rows() -> &'static DeclaredRows {
    &DECLARED_ROWS
}

#[cfg(test)]
mod tests {
    use ds_check::MethodOwner;

    use super::*;

    /// The ambient parses clean and collects with no duplicate definition:
    /// every corpus file shares this member's namespaces. `map` rides both:
    /// the struct in the type namespace, the transform in the value
    /// namespace.
    #[test]
    fn ambient_collects_into_one_clean_package() {
        let mut files = ds_diag::Files::new();
        let file = files.add_source(AMBIENT_FILE, AMBIENT_SOURCE);
        let ast = ds_parse::parse(&files, file).expect("the ambient parses");
        let diags = ds_check::Package::new().add_file(&ast);
        assert!(diags.is_empty(), "duplicate ambient names: {diags:?}");
        let (package, _, diags) = ds_check::resolve_package(&[ast]);
        assert!(diags.is_empty(), "ambient resolution failures: {diags:?}");
        for name in [
            "read_file",
            "str",
            "total_compare",
            "str_compare",
            "char_compare",
            "byte_compare",
            "str_hash",
            "float_hash",
            "char_hash",
            "list_new",
            "list_len",
            "list_get",
            "list_concat",
            "map_new",
            "map_set",
            "map_get",
            "map_len",
            "map_keys",
            "bytes_of",
            "byte_list",
            "byte_at",
            "bytes_concat",
            "bytes_join",
            "bytes_index_of",
            "bytes_find",
            "unwrap_or",
            "unwrap_or_else",
            "ok_or",
            "map_err",
            "open_file",
            "read_raw",
            "close_raw",
            "read_exact",
            "panic",
            "exit",
            "mkdir",
            "remove",
            "close_file",
            "net_connect",
            "send",
            "recv",
            "close_conn",
            "net_listen",
            "accept",
            "close_listener",
            "local_addr",
            "proc_spawn",
            "write",
            "read_out",
            "wait",
            "close_in",
            "read_err",
            "try_wait",
            "time",
            "parse_json",
            "rand",
            "rand_next",
            "rand_seed",
        ] {
            assert!(package.lookup_value(name).is_some(), "`{name}` is ambient");
        }
        for name in [
            "byte",
            "bytes",
            "list",
            "map",
            "ord",
            "hash",
            "io_err",
            "parse_err",
            "net_err",
            "Copyable",
            "file_handle",
            "net_handle",
            "net_listener",
            "proc_handle",
        ] {
            assert!(package.lookup_type(name).is_some(), "`{name}` is ambient");
        }
        for name in ["row", "config", "response"] {
            assert!(
                package.lookup_type(name).is_none(),
                "`{name}` left the ambient (the demo face is gone, the corpus files carrying \
                 their own)"
            );
        }
        assert_eq!(
            package.def(package.lookup_type("map").unwrap()).kind,
            ds_check::DefKind::Struct,
            "the type namespace holds the map struct"
        );
        assert!(
            package.lookup_value("list_map").is_some(),
            "the value namespace holds the map transform"
        );
    }

    /// The declared rows name only ambient functions, and the rows render
    /// in the record's vocabulary.
    #[test]
    fn declared_rows_cover_the_world_surface() {
        let rows = declared_rows();
        assert_eq!(rows.row("read_file").render(), "error | world");
        assert_eq!(rows.row("write_file").render(), "error | world");
        assert_eq!(rows.row("fs_list").render(), "error | world");
        assert_eq!(rows.row("file_size").render(), "error | world");
        for name in ["mkdir", "remove"] {
            assert_eq!(
                rows.row(name).render(),
                "error | world",
                "the path round answers the io_err union"
            );
        }
        for name in [
            "net_connect",
            "net_send",
            "net_recv",
            "net_send_raw",
            "net_recv_raw",
            "http_get",
        ] {
            assert_eq!(rows.row(name).render(), "error | world");
        }
        assert_eq!(
            rows.row("net_close").render(),
            "world",
            "the idempotent close seam is total"
        );
        assert_eq!(rows.row("file_exists").render(), "world");
        assert_eq!(rows.row("open_file").render(), "error | world");
        assert_eq!(rows.row("open_write").render(), "error | world");
        assert_eq!(rows.row("read_raw").render(), "error | world");
        for name in ["write_raw", "flush_raw", "seek_raw"] {
            assert_eq!(rows.row(name).render(), "error | world");
        }
        assert_eq!(rows.row("close_raw").render(), "world");
        for name in ["time", "mono", "sleep", "timeout", "utc_offset"] {
            assert_eq!(
                rows.row(name).render(),
                "world",
                "the time face's `{name}` touches the clock"
            );
            assert_eq!(
                world_caps().bit(name),
                world_caps().bit("time"),
                "`{name}` is a time op, so its row and its attribution agree"
            );
        }
        assert_eq!(rows.row("println").render(), "world");
        assert_eq!(rows.row("eprintln").render(), "world");
        assert_eq!(rows.row("read_line").render(), "world");
        assert_eq!(rows.row("args").render(), "world");
        assert_eq!(rows.row("env").render(), "world");
        assert_eq!(rows.row("proc_run").render(), "error | world");
        assert_eq!(rows.row("cancel").render(), "cancel");
        assert_eq!(
            rows.row("trap").render(),
            "trap",
            "the trap primitive's private spelling rows trap, the die row's own"
        );
        assert_eq!(
            rows.row("panic").render(),
            "trap",
            "the abort rides the trap primitive's row"
        );
        assert_eq!(
            rows.row("exit").render(),
            "trap | world",
            "the deliberate status rides the proc capability's op row and never answers"
        );
        let caps = world_caps();
        assert_eq!(
            caps.bit("exit"),
            caps.bit("args"),
            "the deliberate status is a proc op"
        );
        for name in ["mkdir", "remove"] {
            assert_eq!(
                caps.bit(name),
                caps.bit("read_file"),
                "`{name}` is an fsys op"
            );
        }
        assert!(
            rows.row("list_cons").is_pure(),
            "the combinators are row-pure"
        );
        assert!(
            rows.row("str_concat").is_pure(),
            "the string surface is row-pure"
        );
        assert!(
            rows.row("absent").is_pure(),
            "absent names carry the pure row"
        );
    }

    /// A definition calling the clock face carries the `world` row and the `time` capability
    /// bit the platform subset check reads: the rows are load-bearing, so a native left out of
    /// the table would license under a platform that provides no clock.
    #[test]
    fn the_clock_faces_rows_flow_to_a_caller() {
        let mut files = ds_diag::Files::new();
        let ambient = files.add_source(AMBIENT_FILE, AMBIENT_SOURCE);
        let probe = files.add_source(
            "probe.ds",
            concat!(
                "fn clock () -> int { utc_offset(time()) }\n",
                "fn tick () { sleep(mono()) }\n",
                "fn race () -> int | io_err::timed_out { timeout(1000, () => 1) }\n",
            ),
        );
        let asts = [
            ds_parse::parse(&files, ambient).expect("the ambient parses"),
            ds_parse::parse(&files, probe).expect("the probe parses"),
        ];
        let effects = ds_check::effects_of(&asts, declared_rows(), world_caps());
        for name in ["clock", "tick", "race"] {
            let def = effects
                .defs()
                .iter()
                .find(|def| def.name == name)
                .expect("the probe's definition carries a row");
            assert_eq!(def.row.render(), "world", "`{name}` touches the clock face");
            assert_eq!(
                def.caps,
                world_caps().bit("time"),
                "`{name}` names the time capability, not an unattributed world touch"
            );
        }
    }

    /// The platform subset check's own legs: the timer race is a `time`-capability op, so a caller
    /// under a platform providing no clock refuses and one providing it licenses. The fixture
    /// spells the ambient's signature and reads the ambient's own tables — a missing row licenses
    /// on the console platform, a missing attribution on both.
    #[test]
    fn the_timer_race_needs_the_time_capability() {
        let refused = platform_diags("console");
        assert_eq!(
            refused.len(),
            2,
            "the call and its declaring row: {refused:?}"
        );
        for diag in &refused {
            assert_eq!(diag.code, ds_diag::ErrorCode::PlatformNotProvided);
            assert!(
                diag.message.contains("needs the time"),
                "the refusal names the timer race's capability: {}",
                diag.message
            );
        }
        assert_eq!(platform_diags("time"), Vec::new());
    }

    /// The net server half and the proc capture face are capability ops like the rest: a
    /// console-only platform refuses their call sites at the subset check instead of licensing
    /// them as unattributed world touches. The fixture spells the signatures by hand (a platform
    /// declaration beside the ambient's own is the duplicate refusal) and reads the ambient's
    /// tables.
    #[test]
    fn the_net_server_and_proc_capture_faces_need_their_capabilities() {
        let caps = world_caps();
        for name in [
            "net_listen",
            "net_accept",
            "net_listener_close",
            "net_local_addr",
            "net_accept_tls",
        ] {
            assert_eq!(
                caps.bit(name),
                ds_check::capability_bit("net").expect("`net` is a capability"),
                "`{name}` is a net op"
            );
        }
        for name in [
            "proc_spawn",
            "proc_write",
            "proc_read",
            "proc_wait",
            "proc_close",
            "proc_close_in",
            "proc_read_err",
            "proc_try_wait",
        ] {
            assert_eq!(
                caps.bit(name),
                ds_check::capability_bit("proc").expect("`proc` is a capability"),
                "`{name}` is a proc op"
            );
        }

        let refused = net_proc_diags("console");
        assert!(
            !refused.is_empty(),
            "the console platform refuses the faces"
        );
        for diag in &refused {
            assert_eq!(diag.code, ds_diag::ErrorCode::PlatformNotProvided);
            assert!(
                diag.message.contains("needs the net") || diag.message.contains("needs the proc"),
                "the refusal names the face's capability: {}",
                diag.message
            );
        }
        assert_eq!(net_proc_diags("net, proc"), Vec::new());
    }

    /// The platform subset check over a narrowed platform and one `timeout` call, read against
    /// the ambient's tables. The fixture declares the signature by hand: a platform declaration
    /// beside the ambient's own is the duplicate refusal.
    fn platform_diags(provides: &str) -> Vec<ds_diag::Diagnostic> {
        let source = format!(
            concat!(
                "pub tag int\n",
                "pub enum io_err {{ timed_out }}\n",
                "pub extern fn timeout[t] (nanos: int, thunk: fn() -> t) -> t | \
                 io_err::timed_out\n",
                "platform \"host\" provides <{}>\n",
                "fn race () -> int | io_err::timed_out {{ timeout(10, () => 1) }}\n",
            ),
            provides
        );
        let mut files = ds_diag::Files::new();
        let file = files.add_source("race.ds", &source);
        let ast = ds_parse::parse(&files, file).expect("the fixture parses");
        let effects = ds_check::effects_of(&[&ast], declared_rows(), world_caps());
        ds_check::check_platform(&[&ast], &effects)
    }

    /// The net server half and the proc capture face, read against the ambient's tables under
    /// one provides list.
    fn net_proc_diags(provides: &str) -> Vec<ds_diag::Diagnostic> {
        let source = format!(
            concat!(
                "pub tag int\n",
                "pub tag string\n",
                "pub enum io_err {{ io_other {{ msg: string }} }}\n",
                "pub enum net_err {{ net_other {{ msg: string }} }}\n",
                "pub extern fn net_listen (host: string, port: int) -> int | net_err\n",
                "pub extern fn net_accept (lid: int) -> int | net_err\n",
                "pub extern fn net_local_addr (lid: int) -> string\n",
                "pub extern fn net_accept_tls (lid: int) -> int | net_err\n",
                "pub extern fn proc_spawn (cmd: string) -> int | io_err\n",
                "pub extern fn proc_wait (pid: int) -> int | io_err\n",
                "pub extern fn proc_close (pid: int) -> ()\n",
                "platform \"host\" provides <{}>\n",
                "fn serve () -> () {{\n",
                "  net_listen(\"127.0.0.1\", 0)\n",
                "  net_accept(0)\n",
                "  net_local_addr(0)\n",
                "  net_accept_tls(0)\n",
                "  proc_spawn(\"true\")\n",
                "  proc_wait(0)\n",
                "  proc_close(0)\n",
                "}}\n",
            ),
            provides
        );
        let mut files = ds_diag::Files::new();
        let file = files.add_source("serve.ds", &source);
        let ast = ds_parse::parse(&files, file).expect("the fixture parses");
        let effects = ds_check::effects_of(&[&ast], declared_rows(), world_caps());
        ds_check::check_platform(&[&ast], &effects)
    }

    /// The removed dead declarations stay removed at the honest boundary:
    /// a use of any of them is an unknown name at the checker, never a
    /// callee that checks clean only to refuse at lowering.
    #[test]
    fn the_dead_externs_are_unknown_names() {
        for name in [
            "get",
            "log",
            "close",
            "to_u32_le",
            "read_config",
            "default_config",
            "load_rows",
            "fetch",
            "consume",
            "die",
        ] {
            let mut files = ds_diag::Files::new();
            let ambient = files.add_source(AMBIENT_FILE, AMBIENT_SOURCE);
            let user = files.add_source("use.ds", &format!("fn probe() -> () {{ {name} }}\n"));
            let ambient_ast = ds_parse::parse(&files, ambient).expect("the ambient parses");
            let user_ast = ds_parse::parse(&files, user).expect("the use parses");
            let (_, _, diags) = ds_check::resolve_package(&[ambient_ast, user_ast]);
            assert!(
                diags
                    .iter()
                    .any(|diag| diag.message.contains(&format!("unknown name `{name}`"))),
                "`{name}` must be an unknown name at the checker: {diags:?}"
            );
        }
    }

    /// The trap primitive's spelling stays the ambient file's own:
    /// a user's call resolves the private def but refuses at the file
    /// grain, and a user redeclaring the name collides like any ambient
    /// face — no bare trap spelling ever serves below the host.
    #[test]
    fn the_trap_spelling_stays_private_to_the_ambient_file() {
        let mut files = ds_diag::Files::new();
        let ambient = files.add_source(AMBIENT_FILE, AMBIENT_SOURCE);
        let user = files.add_source("use.ds", "fn probe() -> () { trap(\"boom\") }\n");
        let ambient_ast = ds_parse::parse(&files, ambient).expect("the ambient parses");
        let user_ast = ds_parse::parse(&files, user).expect("the use parses");
        let (_, _, diags) = ds_check::resolve_package(&[ambient_ast, user_ast]);
        assert!(
            diags.iter().any(|diag| diag
                .message
                .contains("`trap` is private to its defining file")),
            "the private extern refuses at the use site: {diags:?}"
        );

        let mut files = ds_diag::Files::new();
        let ambient = files.add_source(AMBIENT_FILE, AMBIENT_SOURCE);
        let user = files.add_source("use.ds", "extern fn trap[t](msg: string) -> t\n");
        let ambient_ast = ds_parse::parse(&files, ambient).expect("the ambient parses");
        let user_ast = ds_parse::parse(&files, user).expect("the use parses");
        let (_, _, diags) = ds_check::resolve_package(&[ambient_ast, user_ast]);
        assert!(
            diags
                .iter()
                .any(|diag| diag.message.contains("`trap` is already defined")),
            "the redeclaration collides with the ambient's name: {diags:?}"
        );
    }

    /// The generated default-bundle facts must match a fresh fold of the
    /// bundle: a member's text edit, a member list change, or a version
    /// bump fails here until `cargo run -p ds-stdlib --example
    /// gen-std-identity` regenerates them. A drifted identity re-keys
    /// every dep row and every cache key that folds one.
    #[test]
    fn the_identity_matches_a_fresh_fold() {
        let package = std_package();
        assert_eq!(
            STD_MEMBER_IDENTITY,
            package
                .member_identity()
                .expect("the default bundle's members fold"),
            "the bundle's member identity drifted; regenerate with `cargo run -p ds-stdlib \
             --example gen-std-identity`"
        );
        let version = package
            .manifest(ds_diag::FileId::new(0))
            .expect("the default bundle's manifest parses")
            .version;
        assert_eq!(
            STD_PACKAGE_VERSION,
            version.to_string(),
            "the bundle's version drifted; regenerate with `cargo run -p ds-stdlib --example \
             gen-std-identity`"
        );
    }

    /// The default @std package is a pure function of the tree: the
    /// manifest names the reserved package at the toolchain's version, the
    /// members are the ambient core beside the migrated members' own
    /// source and the bodied members' file (the migration homes the
    /// un-merge grows), and two calls build byte-identical bundles.
    #[test]
    fn the_default_std_package_carries_the_core_and_the_migrated_members() {
        let package = std_package();
        let manifest = package
            .manifest(ds_diag::FileId::new(0))
            .expect("the bundle's manifest member parses");
        assert_eq!(manifest.name, STD_PACKAGE_NAME);
        assert_eq!(
            manifest.version.to_string(),
            env!("CARGO_PKG_VERSION"),
            "the default package rides the toolchain's version"
        );
        assert!(manifest.deps.is_empty() && manifest.artifacts.is_empty());
        let source_members = package
            .members()
            .iter()
            .filter(|(path, _)| path.as_str() != ds_pkg::MANIFEST_MEMBER)
            .count();
        assert_eq!(
            source_members, 9,
            "the bundle carries the composed core, the codec face, the datetime face, the \
             error-box face, the http face, the fs face, the args face, the members, and the \
             bodied file"
        );
        assert!(
            package.members().iter().any(
                |(path, bytes)| path == AMBIENT_FILE && bytes == BUNDLE_CORE_SOURCE.as_bytes()
            ),
            "the bundle's core member is the shrunk ambient with the json face composed in"
        );
        assert!(
            package
                .members()
                .iter()
                .any(|(path, bytes)| path == CODEC_FILE && bytes == CODEC_SOURCE.as_bytes()),
            "the driver face rides under its own file name"
        );
        assert!(
            package
                .members()
                .iter()
                .any(|(path, bytes)| path == STD_MEMBERS_FILE
                    && bytes == STD_MEMBERS_SOURCE.as_bytes()),
            "the migrated members ride under their own file name"
        );
        assert!(
            package
                .members()
                .iter()
                .any(|(path, bytes)| path == BODIED_FILE && bytes == BODIED_SOURCE.as_bytes()),
            "the bodied members ride under their own file name"
        );
        assert!(
            package
                .members()
                .iter()
                .any(|(path, bytes)| path == ERROR_FILE && bytes == ERROR_SOURCE.as_bytes()),
            "the error-box face rides under its own file name"
        );
        assert!(
            package
                .members()
                .iter()
                .any(|(path, bytes)| path == ARGS_FILE && bytes == ARGS_SOURCE.as_bytes()),
            "the args face rides under its own file name"
        );
        assert_eq!(
            std_package().to_bytes().expect("the fixture frames"),
            package.to_bytes().expect("the fixture frames"),
            "two calls build byte-identical bundles"
        );
    }

    /// The reserved package's public module table names a face per row:
    /// the file is the bundle member carrying it, a composed face naming
    /// the member it composes into (`io` and `json` both ride the core
    /// member), and no internal member file name is a spelling.
    #[test]
    fn the_public_module_table_names_the_composed_faces() {
        assert_eq!(
            STD_MODULES
                .iter()
                .map(|module| module.name)
                .collect::<Vec<_>>(),
            [
                "io", "json", "codec", "datetime", "error", "http", "fs", "args"
            ],
        );
        for module in STD_MODULES {
            assert!(
                [
                    AMBIENT_FILE,
                    CODEC_FILE,
                    DATETIME_FILE,
                    ERROR_FILE,
                    HTTP_FILE,
                    FS_FILE,
                    ARGS_FILE
                ]
                .contains(&module.file),
                "`{}` names a bundle member",
                module.name
            );
        }
        assert!(std_module("io").is_some_and(|module| module.file == AMBIENT_FILE));
        assert!(
            std_module("json").is_some_and(|module| module.file == AMBIENT_FILE),
            "the json face composes into the core member"
        );
        assert!(
            std_module("ambient").is_none(),
            "an internal file name is no module spelling"
        );
        assert!(std_module("std_members").is_none());
        assert!(std_module("bodied").is_none());
        assert!(std_module("csv").is_none());
        assert!(
            std_module("http").is_some_and(|module| module.file == HTTP_FILE),
            "the http face rides under its own member file"
        );
        assert!(
            std_module("fs").is_some_and(|module| module.file == FS_FILE),
            "the fs face rides under its own member file"
        );
    }

    /// The scan refuses exactly the held imports whose module segment the
    /// table does not carry: `@std/io` binds, a false-conditioned import
    /// stays out, and an unconditional unknown module refuses naming it.
    /// Another package's member selection spells the same path shape and
    /// is no `@std` module.
    #[test]
    fn the_module_scan_refuses_an_unknown_segment_naming_it() {
        let mut files = ds_diag::Files::new();
        let file = files.add_source(
            "m.ds",
            concat!(
                "import @std/io (println)\n",
                "import @std/nope (x) if os == \"nostros\"\n",
                "import @std/csv\n",
                "import @lib/helper (twice)\n",
            ),
        );
        let ast = ds_parse::parse(&files, file).expect("the source parses");
        let refusals = std_module_refusals(&[ast]);
        assert_eq!(refusals.len(), 1, "one held unknown module refuses");
        assert!(
            refusals[0].message.contains("`csv` names no public module"),
            "the refusal names the module: {}",
            refusals[0].message
        );
    }

    /// The un-merge's split is one namespace: the shrunk core parses and
    /// resolves clean on its own (a declaring graph's ambient and the
    /// @std package's first member) with every migrated name gone, the
    /// members' and bodied files beside the core compose the @std
    /// package's own compile shape, and the bundle's core member pairs
    /// with the driver face beside them.
    #[test]
    #[allow(clippy::too_many_lines)]
    fn the_split_composes_the_package_and_core_namespaces() {
        let mut files = ds_diag::Files::new();
        let core = files.add_source(AMBIENT_FILE, AMBIENT_CORE_SOURCE);
        let core_ast = ds_parse::parse(&files, core).expect("the core parses");
        let mut collect = ds_check::Package::new();
        let diags = collect.add_file(&core_ast);
        assert!(
            diags.is_empty(),
            "duplicate names inside the core: {diags:?}"
        );
        let members = files.add_source(STD_MEMBERS_FILE, STD_MEMBERS_SOURCE);
        let members_ast = ds_parse::parse(&files, members).expect("the migrated members parse");
        let diags = collect.add_file(&members_ast);
        assert!(
            diags.is_empty(),
            "duplicate names across the core and the members: {diags:?}"
        );
        let bodied = files.add_source(BODIED_FILE, BODIED_SOURCE);
        let bodied_ast = ds_parse::parse(&files, bodied).expect("the bodied members parse");
        let diags = collect.add_file(&bodied_ast);
        assert!(
            diags.is_empty(),
            "duplicate names across the bundle core and the bodied file: {diags:?}"
        );
        // the bundle's core member (the shrunk core with the json face
        // and the json driver's impls composed in) resolves beside the
        // driver face's own member — the impls name the traits, so the
        // two members pair — and the face's free collection-seam calls
        // stay same-file with the core's private externs
        let bundle_file = files.add_source("@bundle-core", BUNDLE_CORE_SOURCE);
        let bundle_core_ast =
            ds_parse::parse(&files, bundle_file).expect("the bundle's core member parses");
        let codec_file = files.add_source(CODEC_FILE, CODEC_SOURCE);
        let codec_ast = ds_parse::parse(&files, codec_file).expect("the driver face parses");
        let (bundle_package, _, bundle_diags) =
            ds_check::resolve_package(&[bundle_core_ast.clone(), codec_ast.clone()]);
        assert!(
            bundle_diags.is_empty(),
            "the bundle's core member resolves beside the driver face: {bundle_diags:?}"
        );
        assert!(
            bundle_package.lookup_type("json").is_some(),
            "`json` lives in the bundle's core member (the composed face)"
        );
        assert!(
            bundle_package.lookup_value("parse_json").is_some(),
            "`parse_json` lives in the bundle's core member (the composed face)"
        );
        for name in [
            "str_trim",
            "str_substring",
            "str_char_at",
            "str_parse_int",
            "view_len",
        ] {
            assert!(
                bundle_package.lookup_value(name).is_some(),
                "`{name}` lives in the bundle's core member (the string face's private seam)"
            );
        }
        let diags = collect.add_file(&codec_ast);
        assert!(
            diags.is_empty(),
            "duplicate names across the bundle core and the codec file: {diags:?}"
        );
        // the @std package's own compile shape: the composed core member
        // and the driver face ahead of the migrated files, one namespace
        let error_file = files.add_source(ERROR_FILE, ERROR_SOURCE);
        let error_ast = ds_parse::parse(&files, error_file).expect("the error-box face parses");
        let http_file = files.add_source(HTTP_FILE, HTTP_SOURCE);
        let http_ast = ds_parse::parse(&files, http_file).expect("the http face parses");
        let fs_file = files.add_source(FS_FILE, FS_SOURCE);
        let fs_ast = ds_parse::parse(&files, fs_file).expect("the fs face parses");
        let (pkg_package, _, pkg_diags) = ds_check::resolve_package(&[
            bundle_core_ast,
            codec_ast,
            members_ast,
            bodied_ast,
            error_ast,
            http_ast,
            fs_ast,
        ]);
        assert!(
            pkg_diags.is_empty(),
            "the package shape resolves: {pkg_diags:?}"
        );
        for name in ["encoder", "decoder"] {
            assert!(
                pkg_package.lookup_type(name).is_some(),
                "`{name}` lives in the @std driver face beside the core"
            );
        }
        assert!(
            pkg_package.lookup_type("any_err").is_some(),
            "`any_err` lives in the @std error-box face beside the core"
        );
        assert!(
            pkg_package.lookup_type("box_err").is_some(),
            "`box_err` lives in the @std error-box face beside the core"
        );
        for name in ["row", "config", "response"] {
            assert!(
                pkg_package.lookup_type(name).is_none(),
                "`{name}` left the @std members' source (the demo face is gone, the corpus files \
                 carrying their own)"
            );
        }
        assert!(
            pkg_package.lookup_value("urls").is_none(),
            "`urls` left the @std members' source (the demo face is gone)"
        );
        for name in ["enumerate", "take", "drop", "flatten", "sum"] {
            assert!(
                pkg_package.lookup_value(name).is_none(),
                "`{name}` left the free namespace (the member tier owns it)"
            );
        }
        for (seam, member) in [
            ("str_trim", "trim"),
            ("str_parse_int", "parse_int"),
            ("str_parse_float", "parse_float"),
            ("str_split", "split"),
            ("str_substring", "substring"),
            ("str_to_upper", "to_upper"),
            ("str_to_lower", "to_lower"),
            ("str_char_at", "char_at"),
            ("str_contains", "contains"),
            ("str_index_of", "index_of"),
            ("str_replace", "replace"),
        ] {
            assert!(
                pkg_package.lookup_value(seam).is_some(),
                "the string face's `{seam}` seam rides the bundle core (private, the member \
                 tier's routing)"
            );
            assert!(
                pkg_package.method_candidates(member).next().is_some(),
                "the string face's `{member}` registers as a member over the bundle core"
            );
        }
        for name in [
            "sqrt",
            "sin",
            "cos",
            "tan",
            "atan2",
            "floor",
            "ceil",
            "round",
            "trunc",
            "ln",
            "exp",
            "pow",
            "abs",
            "str_fixed",
            "trim",
            "parse_int",
            "parse_float",
            "split",
            "substring",
            "to_upper",
            "to_lower",
            "char_at",
            "contains",
            "index_of",
            "replace",
        ] {
            assert!(
                pkg_package.method_candidates(name).next().is_some(),
                "`{name}` registers as a member over the ambient band"
            );
        }
        for name in ["max", "min"] {
            assert!(
                pkg_package.lookup_value(name).is_some(),
                "the generic `{name}` stays in the core beside its primitive members"
            );
        }
        for name in [
            "max",
            "min",
            "enumerate",
            "take",
            "drop",
            "flatten",
            "sum",
            "fold",
            "zip",
        ] {
            assert!(
                pkg_package.method_candidates(name).next().is_some(),
                "`{name}` registers as a member (the collection seams in the core, the pair \
                 beside the float pair)"
            );
        }
        for name in ["par_map", "par_reduce"] {
            assert!(
                pkg_package.lookup_value(name).is_some(),
                "`{name}` lives in the @std bodied file over the private fork seams (the pooled \
                 pair returned with the admission round)"
            );
        }
        for name in ["rand", "rand_next", "rand_seed"] {
            assert!(
                pkg_package.lookup_value(name).is_some(),
                "`{name}` lives in the @std bodied file as the seeded PRNG family"
            );
        }
        assert!(
            pkg_package.lookup_type("json").is_some(),
            "`json` lives in the @std json face beside the core"
        );
        for name in [
            "parse_json",
            "to_json",
            "json_member",
            "json_as_int",
            "json_of_byte",
        ] {
            assert!(
                pkg_package.lookup_value(name).is_some(),
                "`{name}` lives in the @std json face beside the core"
            );
        }
        assert!(
            pkg_package.lookup_type("http_req").is_some(),
            "`http_req` lives in the @std http face beside the core"
        );
        for name in ["serve", "status_text", "percent_decode"] {
            assert!(
                pkg_package.lookup_value(name).is_some(),
                "`{name}` lives in the @std http face beside the core"
            );
        }
        for name in ["path_join", "path_parent", "path_file_name"] {
            assert!(
                pkg_package.lookup_value(name).is_some(),
                "`{name}` lives in the @std fs face beside the core"
            );
        }

        // the declaring graph's ambient shape: the core alone, the
        // members' file's, the json face's, and the ordering pair's names
        // gone
        let mut core_files = ds_diag::Files::new();
        let core_only = core_files.add_source(AMBIENT_FILE, AMBIENT_CORE_SOURCE);
        let core_only_ast = ds_parse::parse(&core_files, core_only)
            .expect("the core parses under its own registry");
        let (core_package, _, core_diags) = ds_check::resolve_package(&[core_only_ast]);
        assert!(
            core_diags.is_empty(),
            "the core resolves standalone: {core_diags:?}"
        );
        for name in ["row", "config", "response"] {
            assert!(
                core_package.lookup_type(name).is_none(),
                "`{name}` left the shrunk core"
            );
        }
        assert!(
            core_package.lookup_value("urls").is_none(),
            "`urls` left the shrunk core"
        );
        for name in ["max", "min"] {
            assert!(
                core_package.lookup_value(name).is_some(),
                "the core carries the generic `{name}` for every registration"
            );
        }
        for name in ["enumerate", "zip"] {
            assert!(
                core_package.lookup_value(name).is_none(),
                "`{name}` left the shrunk core (the @std bodied file's own source)"
            );
        }
        for name in ["par_map", "par_reduce", "fork_map", "fork_reduce"] {
            assert!(
                core_package.lookup_value(name).is_none(),
                "`{name}` left the shrunk core (the fork-join seams ride the @std bodied file)"
            );
        }
        for name in ["rand", "rand_next", "rand_seed"] {
            assert!(
                core_package.lookup_value(name).is_none(),
                "`{name}` left the shrunk core (the PRNG family rides the @std bodied file)"
            );
        }
        assert!(
            core_package.lookup_type("json").is_some(),
            "`json` stays pinned in the core at its declaration position (its case atoms mint              there; the compile seams address ambient mint order positionally)"
        );
        for name in [
            "parse_json",
            "to_json",
            "json_member",
            "json_as_int",
            "json_of_byte",
        ] {
            assert!(
                core_package.lookup_value(name).is_none(),
                "`{name}` left the shrunk core (the @std json face's own source)"
            );
        }
        for (seam, member) in [
            ("int_hex", "hex"),
            ("str_pad_left", "pad_left"),
            ("str_pad_right", "pad_right"),
        ] {
            assert!(
                core_package.lookup_value(seam).is_some(),
                "the `{seam}` seam rides the core (private, the member tier's routing)"
            );
            assert!(
                core_package.method_candidates(member).next().is_some(),
                "the `{member}` registers as a member"
            );
        }
        // the view face: the private seams and the members they route,
        // each member registered under its own receiver's tier
        for (seam, member, owner) in [
            ("str_view", "view", "string"),
            ("view_len", "len", "string_view"),
            ("view_char_at", "char_at", "string_view"),
            ("view_slice", "slice", "string_view"),
            ("view_eq", "eq", "string_view"),
            ("view_text", "text", "string_view"),
        ] {
            assert!(
                core_package.lookup_value(seam).is_some(),
                "the `{seam}` seam rides the core (private, the member tier's routing)"
            );
            assert!(
                core_package
                    .method_candidates(member)
                    .any(|id| matches!(&core_package.method(id).owner, MethodOwner::Inherent(t) if t.as_str() == owner)),
                "the `{member}` registers as a member over `{owner}`"
            );
        }
        for (seam, member) in [
            ("str_trim", "trim"),
            ("str_parse_int", "parse_int"),
            ("str_parse_float", "parse_float"),
            ("str_split", "split"),
            ("str_substring", "substring"),
            ("str_to_upper", "to_upper"),
            ("str_to_lower", "to_lower"),
            ("str_char_at", "char_at"),
            ("str_contains", "contains"),
            ("str_index_of", "index_of"),
            ("str_replace", "replace"),
            ("float_sqrt", "sqrt"),
            ("float_sin", "sin"),
            ("float_cos", "cos"),
            ("float_tan", "tan"),
            ("float_atan2", "atan2"),
            ("float_floor", "floor"),
            ("float_ceil", "ceil"),
            ("float_round", "round"),
            ("float_trunc", "trunc"),
            ("float_ln", "ln"),
            ("float_exp", "exp"),
            ("float_pow", "pow"),
            ("num_abs", "abs"),
            ("str_fixed", "str_fixed"),
            ("list_join", "join"),
        ] {
            assert!(
                core_package.lookup_value(seam).is_some(),
                "the `{seam}` seam rides the core (private, the member tier's routing)"
            );
            assert!(
                core_package.method_candidates(member).next().is_some(),
                "the `{member}` registers as a member"
            );
        }
        assert!(
            core_package.lookup_type("any_err").is_none(),
            "`any_err` left the shrunk core (the @std error-box face's own source)"
        );
        assert!(
            core_package.lookup_type("box_err").is_none(),
            "`box_err` left the shrunk core (the @std error-box face's own source)"
        );
        assert!(
            core_package.lookup_type("http_req").is_none(),
            "`http_req` left the shrunk core (the @std http face's own source)"
        );
        for name in ["serve", "status_text", "percent_decode"] {
            assert!(
                core_package.lookup_value(name).is_none(),
                "`{name}` left the shrunk core (the @std http face's own source)"
            );
        }
        for name in ["path_join", "path_parent", "path_file_name"] {
            assert!(
                core_package.lookup_value(name).is_none(),
                "`{name}` left the shrunk core (the @std fs face's own source)"
            );
        }
        assert!(
            core_package.lookup_value("str_concat").is_some(),
            "`str_concat` stays pinned in the core (the core string face's own seam — the bytes \
             show body and the `+`/`+=` spellings call it)"
        );
    }

    /// The member-tier migration's audit: no free spelling stays an
    /// exported declaration of the merged reading. The
    /// fsys path face's `remove` and the generic `max`/`min` pair stay
    /// exported as globals (a global op over a path, and the ord-routed
    /// pair whose int and float members serve the disjoint receivers),
    /// so neither is listed.
    #[test]
    fn no_retired_free_spelling_stays_exported() {
        let mut files = ds_diag::Files::new();
        let merged = files.add_source(AMBIENT_FILE, AMBIENT_SOURCE);
        let ast = ds_parse::parse(&files, merged).expect("the merged ambient parses");
        let (package, _, diags) = ds_check::resolve_package(&[ast]);
        assert!(
            diags.is_empty(),
            "the merged ambient resolves clean: {diags:?}"
        );
        for name in [
            // the collection member tier
            "get",
            "set",
            "push",
            "clear",
            "concat",
            "len",
            "first",
            "map",
            "filter",
            "partition",
            "reduce",
            "cons",
            "tail",
            "collect",
            "sort",
            "sort_by",
            "take",
            "drop",
            "enumerate",
            "flatten",
            "sum",
            "fold",
            "zip",
            "join",
            "firstof",
            "interleave",
            "select",
            "keys",
            "entries",
            // the string face
            "trim",
            "parse_int",
            "parse_float",
            "split",
            "substring",
            "to_upper",
            "to_lower",
            "char_at",
            "contains",
            "index_of",
            "replace",
            // the float and int math families
            "sqrt",
            "sin",
            "cos",
            "tan",
            "atan2",
            "floor",
            "ceil",
            "round",
            "trunc",
            "ln",
            "exp",
            "pow",
            "abs",
            "str_fixed",
            // the format family and the zero-copy view
            "hex",
            "pad_left",
            "pad_right",
            "view",
            "view_len",
            "view_char_at",
            "view_slice",
            "view_eq",
            "view_text",
        ] {
            let exported: Vec<&str> = package
                .defs()
                .filter(|def| {
                    def.name == name && def.vis.exported() && !def.kind.in_type_namespace()
                })
                .map(|def| def.name.as_str())
                .collect();
            assert!(
                exported.is_empty(),
                "`{name}` left the free surface for the member tier (still exported: {exported:?})"
            );
        }
    }

    /// The one composition every front end registers keeps the
    /// load-bearing spellings: the bare migrated names resolve, the
    /// member tiers register, and the pooled pair stays off the
    /// surface, the composition order the consts pin.
    #[test]
    fn the_merged_reading_composes_the_migrated_names() {
        let mut files = ds_diag::Files::new();
        let file = files.add_source(AMBIENT_FILE, AMBIENT_SOURCE);
        let ast = ds_parse::parse(&files, file).expect("the merged ambient parses");
        let (package, _, diags) = ds_check::resolve_package(&[ast]);
        assert!(
            diags.is_empty(),
            "the merged composition resolves clean: {diags:?}"
        );
        for name in ["row", "config", "response"] {
            assert!(
                package.lookup_type(name).is_none(),
                "the merged reading carries no `{name}` (the demo face is gone)"
            );
        }
        assert!(
            package.lookup_value("urls").is_none(),
            "the merged reading carries no `urls` (the demo face is gone)"
        );
        for name in ["datetime", "any_err", "box_err"] {
            assert!(
                package.lookup_type(name).is_some(),
                "the merged reading keeps `{name}` (every front end composes it)"
            );
        }
        assert!(
            package.lookup_value("utc_datetime").is_some(),
            "the merged reading keeps the datetime face's constructor"
        );
        for name in ["enumerate", "take", "drop", "flatten", "sum"] {
            assert!(
                package.lookup_value(name).is_none(),
                "the merged reading retires the flat `{name}` (the member tier owns it)"
            );
        }
        for name in ["max", "min"] {
            assert!(
                package.lookup_value(name).is_some(),
                "the merged reading resolves the generic `{name}`"
            );
        }
        for name in [
            "max",
            "min",
            "enumerate",
            "take",
            "drop",
            "flatten",
            "sum",
            "fold",
            "zip",
            "len",
            "cons",
            "first",
            "sort",
            "concat",
        ] {
            assert!(
                package.method_candidates(name).next().is_some(),
                "the merged reading registers the `{name}` members (namespace-identical)"
            );
        }
        for name in ["par_map", "par_reduce"] {
            assert!(
                package.lookup_value(name).is_some(),
                "the merged reading keeps the pooled `{name}` on the surface (namespace-identical)"
            );
        }
        for name in ["rand", "rand_next", "rand_seed"] {
            assert!(
                package.lookup_value(name).is_some(),
                "the merged reading keeps the PRNG `{name}` (namespace-identical)"
            );
        }
        for name in ["utc_datetime", "local_datetime", "datetime_str"] {
            assert!(
                package.lookup_value(name).is_some(),
                "the merged reading keeps the datetime `{name}` (namespace-identical)"
            );
        }
        assert!(
            package.lookup_type("any_err").is_some(),
            "the merged reading keeps `any_err` (namespace-identical)"
        );
        assert!(
            package.lookup_type("box_err").is_some(),
            "the merged reading keeps `box_err` (namespace-identical)"
        );
        assert!(
            package.lookup_value("parse_json").is_some(),
            "the merged reading keeps `parse_json` (namespace-identical)"
        );
        assert!(
            package.lookup_value("json_of_byte").is_some(),
            "the merged reading keeps the typed writers (namespace-identical)"
        );
        assert!(
            package.lookup_type("http_req").is_some(),
            "the merged reading keeps `http_req` (namespace-identical)"
        );
        for name in ["serve", "status_text", "percent_decode"] {
            assert!(
                package.lookup_value(name).is_some(),
                "the merged reading keeps the http `{name}` (namespace-identical)"
            );
        }
        for name in ["path_join", "path_parent", "path_file_name"] {
            assert!(
                package.lookup_value(name).is_some(),
                "the merged reading keeps the fs `{name}` (namespace-identical)"
            );
        }
        for name in [
            "sqrt",
            "trim",
            "to_upper",
            "split",
            "index_of",
            "replace",
            "parse_float",
            "join",
        ] {
            assert!(
                package.method_candidates(name).next().is_some(),
                "the merged reading registers the `{name}` member (namespace-identical)"
            );
        }
        // the composition rule the const pins: the merged text is the
        // core, the json face, the members' file, the bodied file,
        // then the codec, datetime, error-box, http, fs, and args faces
        let merged_parts = [
            AMBIENT_CORE_SOURCE,
            JSON_SOURCE,
            STD_MEMBERS_SOURCE,
            BODIED_SOURCE,
            CODEC_SOURCE,
            DATETIME_SOURCE,
            ERROR_SOURCE,
            HTTP_SOURCE,
            FS_SOURCE,
            ARGS_SOURCE,
        ];
        assert_eq!(
            AMBIENT_SOURCE,
            merged_parts.join("\n"),
            "the merged source is the core, the json file, the members' file, the bodied file, \
             then the codec, datetime, error-box, http, fs, and args faces, one newline between \
             neighbors"
        );
    }
}
