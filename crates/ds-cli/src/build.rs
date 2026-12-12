//! The `ds build` subcommand: compile one .ds source to a dsmod module
//! (parse, check, lower, write) — the artifact loads through the existing
//! `ds run <file.dsmod>` path and the cache's file read, and its header
//! carries the compile's content identity (the source's hash for a
//! one-member root, the composed member fold otherwise), which
//! [`ds_mod::read_checked`] verifies. A source with a `ds.pkg` beside it
//! builds as a package: the manifest resolves over the store, the root
//! composes every member of its namespace — one module, exactly
//! what the same package serves as a dep — and the artifact's link
//! table records the resolved graph's identities.

use std::{collections::BTreeMap, path::PathBuf};

use anyhow::{Context, Result};
use clap::Args;
use ds_mod::{Hash128, Module};

use crate::{
    package,
    report::CompileArgs,
    run_cache::{AmbientMode, CacheKeys, RunCache},
    source,
};

/// The `ds build` surface: one source file, one output module.
#[derive(Debug, Args)]
pub struct BuildArgs {
    /// Path to the .ds source file
    file: PathBuf,
    /// Path of the dsmod module to write
    #[arg(short, long)]
    out: PathBuf,
    /// Compile without the stdlib ambient package member
    #[arg(long)]
    no_ambient: bool,
    #[command(flatten)]
    pub(crate) format: CompileArgs,
    /// The target triple whose artifact rows the build selects,
    /// overriding the host triple (the `DS_TARGET` spelling)
    #[arg(long, value_name = "TRIPLE")]
    target: Option<String>,
}

/// Compiles one source and writes its module.
///
/// The compiled module's header hash comes from the pipeline's own
/// member reads (the source's hash for a one-member root, the composed
/// fold over a manifest root's members otherwise), so a checked read
/// here would re-read the file and re-run blake3 over bytes the module
/// already commits to. The written bytes are verified against the
/// module value in debug builds instead.
pub fn build(args: &BuildArgs) -> Result<()> {
    package::apply_target_override(args.target.as_deref());
    source_file(&args.file)?;
    let (module, identities) =
        match package::open(&args.file, args.no_ambient, args.format.error_format)? {
            Some(graph) => {
                let compiled = build_root(&args.file, &graph, args.no_ambient, false)?;
                fill_shared_dep_tier(&graph, args.no_ambient);
                let identities = (!args.no_ambient).then(|| graph.identities().clone());
                (compiled.lowered.into_module(), identities)
            },
            // the bare-specifier switch: a manifest-free source builds over
            // the implicit `@std` graph, the same resolution its run takes —
            // the dep-list writer records its `@std` row off that resolution
            None if !args.no_ambient => {
                let compiled = build_root(
                    &args.file,
                    &package::implicit_std_graph(args.format.error_format),
                    false,
                    true,
                )?;
                (compiled.lowered.into_module(), None)
            },
            None => {
                let prefix = crate::dsi_cache::PrefixCache::discover(true, args.no_ambient);
                let compiled = source::compile(
                    &args.file,
                    args.no_ambient,
                    Some(&prefix),
                    args.format.error_format,
                    source::BundleAfter::Keep,
                )?;
                (compiled.lowered.into_module(), None)
            },
        };
    let module = with_ambient_dep_row(module, identities.as_ref());
    let bytes = ds_mod::write(&module);
    verify_written(&bytes, &module);
    std::fs::write(&args.out, &bytes).with_context(|| format!("writing {}", args.out.display()))?;
    Ok(())
}

/// The input shape gate, `ds run`'s file-shape refusal in the build
/// verb's own words: a wrong-shaped target refuses naming the one-file
/// convention before the compile's read turns it into the raw OS error
/// (this gate's target is one source file, so a directory is a wrong
/// shape whatever its name: an extension-less one meets the extension
/// arms, a `.ds`-named one slips past them and the directory arm
/// catches it with the fact itself — the run path's directory arm is a
/// package-root concept this gate holds no piece of).
fn source_file(path: &std::path::Path) -> Result<()> {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("ds") if !path.is_dir() => Ok(()),
        Some("ds") => anyhow::bail!(
            "`{}` is a directory; ds build compiles .ds sources",
            path.display()
        ),
        Some(other) => anyhow::bail!(
            "`{}` has extension `{other}`; ds build compiles .ds sources",
            path.display()
        ),
        None => anyhow::bail!(
            "`{}` has no extension; ds build compiles .ds sources",
            path.display()
        ),
    }
}

/// One root compile over a resolved graph: the same dep identities,
/// artifact pins, and ambient shape key the prefix tier, and `script`
/// picks the root's parse (the manifest-free source folds its top-level
/// statements, a manifest root keeps the member grammar).
fn build_root(
    file: &std::path::Path,
    graph: &package::Graph,
    no_ambient: bool,
    script: bool,
) -> Result<source::CompiledSource> {
    let pins = graph.artifact_pins();
    let linked = crate::dsi_cache::PrefixCache::discover_linked(true, &CacheKeys {
        identities: graph.identities(),
        artifacts: &pins,
        ambient: AmbientMode::of(no_ambient, script),
    });
    package::compile_root(
        file,
        &package::root_members(file)?,
        graph,
        script,
        Some(&linked),
        None,
    )
}

/// Fills the shared compiled-dep tier from the graph's memoized linked
/// packages after a manifest build: every imported package's module the
/// compile demanded, stored under the graph-free fold a bare built
/// artifact's walk consumes, so `ds build` then `ds run app.dsmod` is
/// self-contained under one compiler build. The entry-script build's
/// own shape writes nothing — no bare walk derives the script fold, the
/// artifacts would be dead files.
fn fill_shared_dep_tier(graph: &package::Graph, no_ambient: bool) {
    let pins = graph.artifact_pins();
    let cache = RunCache::discover_linked(true, &CacheKeys {
        identities: graph.identities(),
        artifacts: &pins,
        ambient: if no_ambient {
            AmbientMode::NoAmbient { script: false }
        } else {
            AmbientMode::Package
        },
    });
    for (name, identity, module) in graph.linked_modules() {
        cache.store_shared_dep(&name, identity, &module);
    }
}

/// Records the composed ambient's dep row on a built package artifact
/// whose root spells no `@std` import: the ambient still composed — its
/// impl bodies lower into the module and its faces answer in the root's
/// own compile — so the row is part of the artifact's world, named at
/// the identity the walk serves for it (the graph's own bundle identity
/// when the manifest declared the dep, the merged ambient's hash
/// otherwise). A bare `ds run` of the artifact derives its shared-dep
/// fold's ambient component from exactly this row — the component every
/// fill folds — so the tier the build wrote is the tier the walk reads.
/// A spelled import already records the row, and a `--no-ambient` build
/// records none, its fills folding the absence alike.
fn with_ambient_dep_row(module: Module, identities: Option<&BTreeMap<String, Hash128>>) -> Module {
    let Some(identities) = identities else {
        return module;
    };
    let ambient = crate::ambient_dsmod::AMBIENT_MODULE_NAME;
    if module.deps().iter().any(|dep| dep.name == ambient) {
        return module;
    }
    let hash = identities
        .get(ambient)
        .copied()
        .unwrap_or_else(crate::run::merged_ambient_identity);
    module.with_dep(ambient, hash)
}

/// Debug-build check that the writer emitted bytes its own reader returns as
/// the same module: a writer/reader drift fails every debug build and test
/// run rather than landing a corrupt artifact.
fn verify_written(bytes: &[u8], module: &Module) {
    if cfg!(debug_assertions) {
        let read_back = ds_mod::read(bytes).expect("the written module must read back");
        assert_eq!(
            &read_back, module,
            "the written module must read back unchanged"
        );
    }
}
