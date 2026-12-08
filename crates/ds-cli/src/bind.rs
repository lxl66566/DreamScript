//! The `ds bind` subcommand: the binding face over the packages store.
//! Each `[artifacts]` library the manifest graph resolves installs
//! content-addressed on the run path's own rule (a missing artifact
//! refusing before anything binds), then binds: the host loader takes
//! the installed file by its path, and the export reader enumerates the
//! library's C symbols — the report naming what a source-level extern
//! round will address. Binding reports the symbols the consumption seam
//! routes calls through: a scalar-signature extern binds to the installed
//! library and calls the symbol at run, the wider marshaling surface
//! refusing at lowering with the seam named, and the ABI contract clauses
//! (a bound extern means panic=abort, a blocking foreign call pins its
//! fiber) hold from the first bound library.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow, bail};
use clap::Args;
use ds_pkg::{ArtifactBound, Store};

use crate::report::CompileArgs;

/// The `ds bind` surface: one package-shaped root, optionally one
/// named artifact of it.
#[derive(Debug, Args)]
pub struct BindArgs {
    /// Path of a .ds source with a ds.pkg beside it, or of the package
    /// root holding the ds.pkg
    root: PathBuf,
    /// Bind only the named `[artifacts]` entry (default: every artifact
    /// row the graph resolves for the host)
    #[arg(long)]
    artifact: Option<String>,
    /// Bind every declared target variant, not the host-selected rows
    #[arg(long, conflicts_with = "artifact")]
    all: bool,
    #[command(flatten)]
    pub(crate) format: CompileArgs,
    /// The target triple whose rows bind, overriding the host triple (the
    /// `DS_TARGET` spelling)
    #[arg(long = "target", value_name = "TRIPLE")]
    target_triple: Option<String>,
}

/// Binds the root's installed artifact libraries and reports each
/// one's exported C symbols.
///
/// # Errors
///
/// No package beside the root, every resolution and install refusal
/// the run path reports, an artifact the manifest does not name, a
/// library the host loader refuses, and bytes whose export tables do
/// not read.
pub fn bind(args: &BindArgs) -> Result<()> {
    crate::package::apply_target_override(args.target_triple.as_deref());
    let entry = entry_of(&args.root)?;
    let Some(graph) = crate::package::open(&entry, false, args.format.error_format)? else {
        bail!(
            "{} declares no package: no ds.pkg sits beside it, so nothing declares an artifact",
            args.root.display()
        );
    };
    // the same store the install wrote into: the run path's open already
    // resolved the cache root, so the root answers here too
    let root = ds_pkg::store::cache_root().ok_or_else(|| {
        anyhow!("no cache root resolves ($DS_CACHE unset, no user cache directory)")
    })?;
    let store = Store::open(&root);
    if args.all {
        // every declared variant, rows in canonical order per name
        if graph.all_artifacts().is_empty() {
            bail!(
                "the resolved graph of {} declares no [artifacts] entry: no native library is \
                 pinned",
                args.root.display()
            );
        }
        for (name, model) in graph.all_artifacts() {
            for (triple, hash) in &model.targets {
                bind_one(&store, name, &ArtifactBound {
                    ver: model.ver,
                    target: triple.clone(),
                    hash: *hash,
                })?;
            }
        }
        return Ok(());
    }
    let artifacts = graph.artifacts();
    if artifacts.is_empty() {
        bail!(
            "the resolved graph of {} declares no [artifacts] entry: no native library is pinned",
            args.root.display()
        );
    }
    let selected = select(artifacts, args.artifact.as_deref())?;
    for (name, artifact) in selected {
        bind_one(&store, name, artifact)?;
    }
    Ok(())
}

/// The entry path whose parent holds the manifest: a file root stands
/// as itself (the run/build rule); a directory root names the package
/// root, the manifest inside it serving the same discovery.
///
/// # Errors
///
/// A missing root, and a directory holding no ds.pkg.
fn entry_of(root: &Path) -> Result<PathBuf> {
    anyhow::ensure!(root.exists(), "{} does not exist", root.display());
    if root.is_dir() {
        anyhow::ensure!(
            root.join(crate::package::MANIFEST_FILE).is_file(),
            "{} holds no ds.pkg",
            root.display()
        );
        // the parent rule reads the manifest beside a file: any child
        // path of the root serves, and nothing reads the child itself
        return Ok(root.join("_.ds"));
    }
    Ok(root.to_path_buf())
}

/// The artifacts this bind reports: the whole graph's, or the one the
/// flag names — an unknown name refusing with the declared spellings.
fn select<'a>(
    artifacts: &'a BTreeMap<String, ArtifactBound>,
    only: Option<&'a str>,
) -> Result<Vec<(&'a str, &'a ArtifactBound)>> {
    match only {
        None => Ok(artifacts
            .iter()
            .map(|(name, bound)| (name.as_str(), bound))
            .collect()),
        Some(name) => {
            let Some(bound) = artifacts.get(name) else {
                let declared = artifacts
                    .keys()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join(", ");
                bail!(
                    "the manifest declares no artifact `{name}`{}",
                    if declared.is_empty() {
                        String::new()
                    } else {
                        format!(" (declared: {declared})")
                    }
                );
            };
            Ok(vec![(name, bound)])
        },
    }
}

/// Binds and reports one installed artifact: the loader takes the
/// library by its content-addressed path and the export reader
/// enumerates its C symbols, the report naming the bound identity.
///
/// # Errors
///
/// A library the host loader refuses (a foreign target triple among the
/// causes, the declared target named beside the refusal), bytes that
/// vanished from the store, and export tables that do not read.
fn bind_one(store: &Store, name: &str, artifact: &ArtifactBound) -> Result<()> {
    let path = store.artifact_path(artifact.hash);
    // the bytes validate by their own hash before the host loader maps
    // them; the loader taking the file is the bind, the handle stays
    // live through the report and releases after it
    let bytes = store
        .load_artifact(artifact.hash)
        .with_context(|| format!("artifact `{name}` reads back from the store"))?
        .with_context(|| format!("artifact `{name}` {} is not installed", artifact.ver))?;
    let _bound = ds_ffi::Library::open(&path).map_err(|error| {
        anyhow!(
            "{error}; the artifact declares the target `{}`, and a library built for another \
             triple is among the refusals (the host triple is `{}`)",
            artifact.target,
            ds_pkg::cfg_host_triple()
        )
    })?;
    let exports = ds_ffi::exports(&bytes)
        .with_context(|| format!("artifact `{name}`'s export tables refuse to read"))?;
    println!(
        "bound `{name}` {} for {} (blake3:{})",
        artifact.ver, artifact.target, artifact.hash
    );
    println!("  {} exported C symbol(s)", exports.len());
    for export in &exports {
        // a recorded data kind is annotated: the name enumerates, and a
        // source `extern fn` addressing it refuses at its own call site
        match export.kind {
            ds_ffi::ExportKind::Object | ds_ffi::ExportKind::Tls => {
                println!("  {} ({})", export.name, export.kind.recorded());
            },
            _ => println!("  {}", export.name),
        }
    }
    Ok(())
}
