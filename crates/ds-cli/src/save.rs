//! The `ds save` subcommand: install one working-tree package into the
//! content-addressed store — the manifest below the root plus every .ds
//! source under it, framed as the canonical bundle and installed under
//! its own identity, which the install reports so a dependent's manifest
//! can pin it. The save compiles first — the same linked compile a
//! consumer's link walk runs over the saved package — so a producer
//! whose members refuse names its own error at the save boundary
//! instead of a consumer's failed link. The install stays the verb's
//! only store write. A manifest carrying a path dep refuses: the
//! installed bundle keeps the row, and a store-served package declaring
//! a path dep is one no consumer's resolution links — the row-to-pin
//! conversion belongs to the publish verb.
//!
//! A root with no manifest generates one instead of demanding it (the
//! script-mode freeze): the members' imports name the deps the package
//! used, the one name that resolves manifest-free — the reserved `@std`
//! package at the toolchain's own version and content — pins into a
//! generated ds.pkg, and the ordinary save reads it back, compiles, and
//! installs. A member-selector import of that package (`@std/<module>`)
//! pins nothing: the declaration takes the shrunk-core reading only when
//! the dep row is there, and a listed row would demand an import for
//! every migrated name a merged-reading script reaches bare. Any other
//! import resolves nowhere manifest-free, so the generation refuses
//! loudly and writes nothing.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow, bail};
use clap::Args;
use ds_diag::{Diagnostic, Files};
use ds_parse::{ItemKind, parse};
use ds_pkg::{DepBound, Package, Store, Version};

use crate::{
    package::{self, MANIFEST_FILE},
    report::{self, CompileArgs, ErrorFormat},
    scaffold, source,
};

/// The `ds save` surface: one package root.
#[derive(Debug, Args)]
pub struct SaveArgs {
    /// Path of the package root: the directory holding ds.pkg
    dir: PathBuf,
    #[command(flatten)]
    pub(crate) format: CompileArgs,
}

/// Installs one package root's bundle into the store.
///
/// # Errors
///
/// An unreadable or drifting manifest (or one the generation cannot
/// honestly write), a manifest carrying a path dep row, a root with no
/// .ds source, a bundle the framing refuses, a package the save-time
/// compile or its own resolution refuses, and a store the platform will
/// not write.
pub fn save(args: &SaveArgs) -> Result<()> {
    // The root resolves once: a lexically spelled `.` or `..` names no
    // directory, and a generated manifest takes the directory's own name.
    let dir = ds_pkg::canonicalize_bare(&args.dir);
    let manifest_path = dir.join(MANIFEST_FILE);
    if !manifest_path.is_file() {
        generate_manifest(&dir, &manifest_path, args.format.error_format)?;
    }
    let manifest = package::read_manifest(&manifest_path, args.format.error_format)?;
    // A path-dep row installs a bundle no consumer can link: resolution
    // refuses a store-served package declaring a path dep, because the
    // fetched bundle carries no directory to resolve against. The
    // refusal precedes every tree read; the row-to-pin conversion is
    // the publish verb's work.
    for (name, bound) in &manifest.deps {
        let DepBound::Path { path } = bound else {
            continue;
        };
        bail!(
            "the manifest declares the path dep `{name}` (path = \"{path}\"); a saved bundle \
             carries no directory to resolve a path against — pin the row in ds.pkg instead (save \
             the dep and copy the identity its install prints); publishing converts path deps to \
             pins"
        );
    }
    if manifest.name == ds_stdlib::STD_PACKAGE_NAME {
        bail!(
            "`{}` is the reserved standard-library package name; the toolchain's default install \
             owns it and a user package cannot be saved under it",
            ds_stdlib::STD_PACKAGE_NAME
        );
    }
    let sources = collect_members(&dir)?;
    let texts = member_texts(&sources)?;
    let bundle = Package::new(&manifest, sources).map_err(|error| anyhow!("{error}"))?;
    let Some(root) = ds_pkg::store::cache_root() else {
        bail!(
            "no cache root resolves ($DS_CACHE unset, no user cache directory); ds save installs \
             into the package store below it"
        );
    };
    // The save-time compile gate: the package compiles exactly as a
    // consumer's link walk compiles it, so a producer-side refusal
    // (a spoofed ambient-trait declaration among the check refusals)
    // names the producer's own error here, and nothing installs over a
    // broken artifact.
    let hash = bundle
        .content_hash()
        .map_err(|error| anyhow!("the bundle does not frame: {error}"))?;
    package::compile_for_save(&dir, &manifest.name, &texts, hash, args.format.error_format)
        .context("ds save refuses to install a package a consumer's link compile would refuse")?;
    let store = Store::open(&root);
    let identity = store.install(&bundle).map_err(|error| anyhow!("{error}"))?;
    println!(
        "saved {} {} as blake3:{identity}",
        manifest.name, manifest.version
    );
    Ok(())
}

/// The manifest-free half of the verb: the walked members parse in the
/// package-member grammar (the grammar the generated package's members
/// live under), the imports they record name the deps the package used,
/// and the resolvable one pins into a generated ds.pkg — the reserved
/// `@std` package at the toolchain's own version and bundle content,
/// the pin the resolution validates the default install against. A
/// whole-package spelling pins it; a member-selector spelling
/// (`import @std/io`) pins nothing on its own, since the row is what
/// switches a compile to the shrunk core, where every migrated name
/// needs its own import — the selector binds beside a row another
/// member's whole-package import writes, and a tree carrying both
/// spellings saves that way. A self-named import stays local (the link
/// validation's own rule); any other name refuses, nothing written — a
/// manifest pinning an unresolvable import would install a package no
/// consumer links.
///
/// # Errors
///
/// A root with no .ds source, a member outside UTF-8 or the
/// package-member grammar, a directory whose name no manifest can
/// carry, and a manifest already at the path (a concurrent writer's
/// race; the ordinary path refuses the same way).
fn generate_manifest(dir: &Path, manifest_path: &Path, format: ErrorFormat) -> Result<()> {
    let mut manifest = scaffold::scaffold_manifest(dir)?;
    let texts = member_texts(&collect_members(dir)?)?;
    let mut files = Files::new();
    // each linked name beside whether the member links the package
    // whole: the reserved package's first occurrence of each shape
    let mut used: Vec<(String, bool)> = Vec::new();
    for (path, text) in &texts {
        let file = files.add_source(path.clone(), text);
        let ast = parse(&files, file)
            .map_err(|diags| member_parse_refusal(path, &diags, &files, format))?;
        for block in &ast.blocks {
            for item in &block.items {
                let ItemKind::Import(import) = &item.kind else {
                    continue;
                };
                if !source::import_held(import) {
                    continue;
                }
                let name = source::import_link_name(import);
                let whole = import.path.segments.len() == 1;
                if !used.contains(&(name.clone(), whole)) {
                    used.push((name, whole));
                }
            }
        }
    }
    let mut pins_std = false;
    for (name, whole) in used {
        if name == manifest.name {
            continue;
        }
        if name != ds_stdlib::STD_PACKAGE_NAME {
            bail!(
                "the members import `{name}`, which resolves nowhere manifest-free; declare it \
                 under [deps] in ds.pkg with its version and blake3 pin (a saved package's \
                 install prints the pin), or `ds link <dir>` for a local package"
            );
        }
        pins_std |= whole;
    }
    let mut deps = BTreeMap::new();
    if pins_std {
        deps.insert(ds_stdlib::STD_PACKAGE_NAME.to_owned(), DepBound::Pin {
            ver: Version::parse(ds_stdlib::STD_PACKAGE_VERSION)
                .expect("the toolchain's own @std version parses"),
            hash: ds_stdlib::std_package()
                .content_hash()
                .map_err(|error| anyhow!("{error}"))?,
        });
    }
    manifest.deps = deps;
    scaffold::write_manifest(dir, &manifest)?;
    eprintln!(
        "generated {} {} at {}",
        manifest.name,
        manifest.version,
        manifest_path.display()
    );
    Ok(())
}

/// A member outside the package-member grammar refuses the generation,
/// its diagnostics rendering the way the manifest's own drift
/// diagnostics render.
fn member_parse_refusal(
    path: &str,
    diags: &[Diagnostic],
    files: &Files,
    format: ErrorFormat,
) -> anyhow::Error {
    report::emit_diagnostics(format, diags, files);
    anyhow!(
        "member `{path}` does not parse ({} diagnostic(s))",
        diags.len()
    )
}

/// Every .ds source below the root, keyed by its '/'-separated path
/// relative to the root (the bundle's member grammar); other files stay
/// out of the bundle. The walk itself never follows a directory link
/// and admits a .ds link only inside the root.
///
/// # Errors
///
/// An unreadable directory or member, and a root holding no .ds source.
fn collect_members(root: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let mut members = Vec::new();
    for path in package::walk_sources(root)? {
        let bytes = fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let relative = path
            .strip_prefix(root)
            .expect("the walk started at the root");
        let member = relative
            .components()
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        members.push((member, bytes));
    }
    if members.is_empty() {
        bail!("{} holds no .ds source member", root.display());
    }
    Ok(members)
}

/// The walked members as the text pairs the compile reads: a member the
/// platform encodes outside UTF-8 refuses — a source member compiles or
/// it does not save.
///
/// # Errors
///
/// A member whose bytes are not UTF-8 text.
fn member_texts(members: &[(String, Vec<u8>)]) -> Result<Vec<(String, String)>> {
    members
        .iter()
        .map(|(path, bytes)| {
            let text = std::str::from_utf8(bytes)
                .map(str::to_owned)
                .map_err(|_| anyhow!("package member `{path}` is not UTF-8 source text"))?;
            Ok((path.clone(), text))
        })
        .collect()
}
