//! Wall-clock A/B pair over the cache-probe shape on the provider seam: a
//! store holding many installed bundles, a root manifest pinning a subset,
//! and one probe = a fresh provider's resolution plus the materialization of
//! every resolved dep's member identity — the work `ds info`'s prefix tier
//! and the LSP's linked surfaces pay per probe. The arms differ only in
//! the materialization: the `per_dep_loads` arm loads each resolved dep's
//! bundle the way the probe worked before the seam carried identities, the
//! `seam` arm reads the seam-carried identities the probe reads today (the
//! provider folds them where it decodes each demand's pinned bundle, so the
//! probe's own work beyond resolution is the field read — and the
//! resolution under it reads one file per demand, never the installed
//! population). The interleaved ratio is the seam fold's saving, and the
//! seam arm is the candidate so a losing fold reads as a regression. The
//! pair body sits in the microsecond band, so `.confirm_draws(1)` forces
//! the fresh-process redraw the cost-adaptive default would skip there,
//! keeping the verdict stable against placement luck.

use std::{fmt::Write as _, hint::black_box, path::Path};

use ds_diag::FileId;
use ds_mod::Hash128;
use ds_pkg::{Demand, Fetched, Manifest, Package, Store, StoreProvider, resolve};

/// The installed bundles the store holds beside the root's deps: each
/// demand's pin directs its own store read, so the unrelated bundles
/// price nothing — the population stays so the fixture keeps the shape
/// a store-wide scan used to price.
const INSTALLED: usize = 64;

/// The root's pinned deps: the per-probe per-dep work prices these.
const DEPS: usize = 16;

/// Each bundle's member count and member size: a mid-sized package.
const MEMBERS: usize = 4;
const MEMBER_BYTES: usize = 2048;

/// One fixture bundle: `MEMBERS` source members of `MEMBER_BYTES`
/// deterministic bytes over a dep-free manifest.
fn bundle(index: usize) -> Package {
    let manifest = Manifest::parse(
        &format!("name = \"@p{index}\"\nversion = \"1.0.0\"\n"),
        FileId::new(0),
    )
    .expect("fixture manifest parses");
    let sources = (0..MEMBERS).map(|member| {
        // ASCII text: the member fold refuses bytes a compile cannot
        // read, so the fixture members must be UTF-8
        let bytes: Vec<u8> = (0..MEMBER_BYTES)
            .map(|byte| b'a' + u8::try_from((index ^ member ^ byte) % 26).expect("below 26"))
            .collect();
        (format!("m{member}.ds"), bytes)
    });
    Package::new(&manifest, sources).expect("fixture bundle builds")
}

/// The probe fixture: a store with `INSTALLED` bundles and the root
/// manifest pinning the first `DEPS`.
fn fixture() -> (tempfile::TempDir, Store, Manifest) {
    let dir = tempfile::tempdir().expect("the scratch dir creates");
    let store = Store::open(dir.path());
    let mut pins = String::new();
    for index in 0..INSTALLED {
        let package = bundle(index);
        let hash = store.install(&package).expect("the fixture installs");
        if index < DEPS {
            // one write per dep line: String formatting never fails
            let _ = writeln!(
                pins,
                "@p{index} = {{ ver = \"1.0.0\", hash = \"blake3:{hash}\" }}"
            );
        }
    }
    let root = Manifest::parse(
        &format!("name = \"app\"\nversion = \"0.1.0\"\n\n[deps]\n{pins}"),
        FileId::new(0),
    )
    .expect("the root manifest parses");
    (dir, store, root)
}

/// One probe over the per-dep bundle loads, the probe shape before the
/// seam carried identities: a fresh provider resolves, then each
/// resolved dep's bundle loads and validates from the store and the
/// member identity folds over the decoded members.
fn probe_over_per_dep_loads(store: &Store, root: &Manifest) -> Vec<Hash128> {
    let mut provider = StoreProvider::cached(store);
    let resolved = resolve(root, Path::new("."), |name, demand| match demand {
        Demand::Registry { ver, pin } => provider.fetch(name, ver, pin),
        Demand::Path { .. } => Fetched::Refused("the bench serves no path".to_owned()),
    })
    .expect("the fixture resolves");
    resolved
        .deps()
        .values()
        .map(|package| {
            let bundle = store
                .load(package.content_hash)
                .expect("the fixture bundle loads")
                .expect("the fixture bundle is installed");
            ds_pkg::member_identity(
                bundle
                    .members()
                    .iter()
                    .filter(|(path, _)| path.as_str() != ds_pkg::MANIFEST_MEMBER)
                    .map(|(path, bytes)| (path.as_str(), bytes.as_slice())),
            )
            .expect("the fixture members fold")
        })
        .collect()
}

/// One probe over the seam-carried identities, the probe shape today: a
/// fresh provider resolves and each resolved dep's identity reads off
/// the seam's answer — no bundle loads, no member extraction.
fn probe_over_the_seam(store: &Store, root: &Manifest) -> Vec<Hash128> {
    let mut provider = StoreProvider::cached(store);
    let resolved = resolve(root, Path::new("."), |name, demand| match demand {
        Demand::Registry { ver, pin } => provider.fetch(name, ver, pin),
        Demand::Path { .. } => Fetched::Refused("the bench serves no path".to_owned()),
    })
    .expect("the fixture resolves");
    resolved
        .deps()
        .values()
        .map(|package| package.member_identity)
        .collect()
}

fn main() {
    let registry = tourbillon::RegistryBuilder::new().ab_pair(
        tourbillon::ab_pair(
            "probe/identities",
            fixture,
            |fixture| {
                black_box(probe_over_the_seam(&fixture.1, &fixture.2));
            },
            |fixture| {
                black_box(probe_over_per_dep_loads(&fixture.1, &fixture.2));
            },
        )
        .with_arm_names("seam", "per_dep_loads")
        .group(["probe"])
        .throughput(tourbillon::Throughput::Elements(DEPS as u64))
        .confirm_draws(1),
    );
    tourbillon::main_with(registry);
}
