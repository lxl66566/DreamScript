//! The scaffolding verbs: `ds init`, `ds new`, and `ds link`. A package
//! starts here instead of a hand-written `ds.pkg`: `init` manifests the
//! current directory, `new` manifests a fresh subdirectory with the
//! runnable skeleton beside it, and `link` records a local package as a
//! path dep. The written manifest is always the canonical serializer's
//! bytes, so a scaffolded file loads back byte-identically. `init` and
//! `link` create nothing else — they adopt directories that may already
//! hold sources — while `new`'s fresh package runs and tests cold: the
//! entry `main.ds`, one example test below `tests/`, a `.gitignore`
//! naming the one in-tree artifact shape, and a three-line README.

use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{self, Write as _},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use clap::Args;
use ds_pkg::{DepBound, Manifest, Version, valid_dep_path, valid_name};

use crate::package::{self, MANIFEST_FILE};

/// The version a scaffolded manifest declares: the smallest honest
/// start, three canonical components.
pub(crate) const SCAFFOLD_VERSION: Version = Version::new(0, 1, 0);

/// The skeleton's entry file, `ds fmt`-clean: a value-less `fn main`
/// answers unit, the run exiting 0 silent — no cute output, the first
/// edit replacing the body.
const SKELETON_ENTRY: &str = "\
/// The package's entry: a value-less main answers unit, the run
/// exiting 0 silent.
fn main() {}
";

/// The skeleton's one example test, `ds fmt`-clean: the top-level
/// statements fold into the test entry composed beside the package's
/// own members, and the @std assert family gates the run — the merged
/// reading serves the symbol-selective import, no dep row needed.
const SKELETON_TEST: &str = r#"// One test: the file's top-level statements fold into the test entry,
// composed beside the package's own members, and exit 0 is the verdict.
import @std (assert_eq_int)

assert_eq_int(2 + 2, 4, "arithmetic holds")
"#;

/// The skeleton's `.gitignore`: the only artifact shape a working tree
/// can accumulate. The caches live under `$DS_CACHE` outside the tree
/// (the user's cache dir by default) and the manifest is the lockfile,
/// so no cache dir name or lock row belongs here.
const SKELETON_GITIGNORE: &str = "*.dsmod\n";

/// The skeleton's README, the package's three-line manifest: the name,
/// the layout, the two commands.
fn skeleton_readme(name: &str) -> String {
    format!(
        "# {name}\n\nThe entry `main.ds` declares `fn main`; every `.ds` below `tests/` is a test \
         composed beside the package's members. `ds run .` runs the entry and `ds test .` runs \
         the tests.\n"
    )
}

/// The `ds init` surface: no arguments, the current directory.
#[derive(Debug, Args)]
pub struct InitArgs {}

/// The `ds new` surface: one package name.
#[derive(Debug, Args)]
pub struct NewArgs {
    /// The new package's name: also the created directory's path below
    /// the current one
    name: String,
}

/// The `ds link` surface: one package directory to link.
#[derive(Debug, Args)]
pub struct LinkArgs {
    /// The package directory to link, spelled relative to the current
    /// one (`..` segments allowed)
    path: String,
}

/// Writes a ds.pkg manifest for the current directory.
///
/// # Errors
///
/// A directory whose name no manifest can carry, and a manifest already
/// present — the verb never overwrites one.
pub fn init(_args: &InitArgs) -> Result<()> {
    let dir = current_dir()?;
    let manifest = scaffold_manifest(&dir)?;
    write_manifest(&dir, &manifest)?;
    println!(
        "initialized {} {} at {}",
        manifest.name,
        manifest.version,
        dir.join(MANIFEST_FILE).display()
    );
    Ok(())
}

/// Creates a new package directory below the current one and writes
/// its manifest with the runnable skeleton beside it.
///
/// # Errors
///
/// A name outside the package-name grammar or the reserved
/// standard-library name, a path already at the target, and a write the
/// platform refuses.
pub fn new(args: &NewArgs) -> Result<()> {
    let parent = current_dir()?;
    let dir = parent.join(&args.name);
    if dir.symlink_metadata().is_ok() {
        bail!(
            "`{}` already exists; ds new creates a fresh package directory",
            dir.display()
        );
    }
    let manifest = scaffold_manifest_named(&args.name)?;
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    write_manifest(&dir, &manifest)?;
    write_skeleton(&dir, &manifest.name)?;
    println!(
        "created {} ({} {})",
        dir.display(),
        manifest.name,
        manifest.version
    );
    Ok(())
}

/// Adds one path dep row to the current directory's manifest, creating
/// the manifest with the init semantics when none is present — linking
/// is an explicit act. The row's name is the linked package's own, its
/// path the spelling resolution reads relative to this package's root.
///
/// # Errors
///
/// A path outside the dep-path grammar, a target that holds no
/// parseable manifest or the reserved standard-library name, a
/// manifest already declaring the dep, and a write the platform
/// refuses.
pub fn link(args: &LinkArgs) -> Result<()> {
    let dir = current_dir()?;
    // the row records `/`-separated text whatever separator the
    // platform spells: the manifest grammar's path is forward slashes
    let path = args.path.replace('\\', "/");
    if !valid_dep_path(&path) {
        bail!(
            "`{path}` is not a relative directory path (`/`-separated segments, `..` allowed, no \
             leading or trailing separator, no `:` in any segment); ds link records the linked \
             package relative to this one"
        );
    }
    let target = dir.join(&path);
    let target_manifest = target.join(MANIFEST_FILE);
    if !target_manifest.is_file() {
        bail!(
            "{} holds no ds.pkg; ds link names a package directory (ds init one there first)",
            target.display()
        );
    }
    let declared = package::read_manifest(&target_manifest, crate::report::ErrorFormat::Human)?;
    if declared.name == ds_stdlib::STD_PACKAGE_NAME {
        bail!(
            "`{}` is the reserved standard-library package name; the toolchain's own package owns \
             it and a path dep cannot take it",
            declared.name
        );
    }
    let manifest_path = dir.join(MANIFEST_FILE);
    let mut manifest = if manifest_path.is_file() {
        package::read_manifest(&manifest_path, crate::report::ErrorFormat::Human)?
    } else {
        let manifest = scaffold_manifest(&dir)?;
        println!(
            "initialized {} {} at {}",
            manifest.name,
            manifest.version,
            manifest_path.display()
        );
        manifest
    };
    if manifest.deps.contains_key(declared.name.as_str()) {
        bail!(
            "`{}` already declares a dep in {}; ds link does not repoint an existing row",
            declared.name,
            manifest_path.display()
        );
    }
    manifest
        .deps
        .insert(declared.name.clone(), DepBound::Path { path: path.clone() });
    fs::write(&manifest_path, manifest.to_text())
        .with_context(|| format!("writing {}", manifest_path.display()))?;
    println!("linked {} at {}", declared.name, path);
    println!("[deps.{}]", declared.name);
    println!("path = \"{path}\"");
    Ok(())
}

/// The current directory, the verbs' implicit target.
///
/// # Errors
///
/// The platform answering no working directory.
fn current_dir() -> Result<PathBuf> {
    std::env::current_dir().context("no working directory answers")
}

/// The canonical scaffolded manifest for one package directory: the
/// directory's own name at the scaffold version, no deps, no artifacts.
///
/// # Errors
///
/// A directory with no name (a filesystem root), and a name the named
/// form refuses.
pub(crate) fn scaffold_manifest(dir: &Path) -> Result<Manifest> {
    let Some(name) = dir.file_name().and_then(|name| name.to_str()) else {
        bail!(
            "{} has no directory name to take as the package name; write ds.pkg by hand",
            dir.display()
        );
    };
    scaffold_manifest_named(name)
}

/// The scaffolded manifest under one explicit name: grammar-valid,
/// never the reserved standard-library name.
///
/// # Errors
///
/// The reserved `@std` name, and a name outside the package-name
/// grammar.
pub(crate) fn scaffold_manifest_named(name: &str) -> Result<Manifest> {
    if name == ds_stdlib::STD_PACKAGE_NAME {
        bail!(
            "`{}` is the reserved standard-library package name; the toolchain's default install \
             owns it and a user package cannot take it",
            ds_stdlib::STD_PACKAGE_NAME
        );
    }
    if !valid_name(name) {
        bail!(
            "`{name}` is not a package name (lowercase `/`-separated segments; the leading `@` \
             sigil names a single segment)"
        );
    }
    Ok(Manifest {
        name: name.to_owned(),
        version: SCAFFOLD_VERSION,
        deps: BTreeMap::new(),
        artifacts: BTreeMap::new(),
    })
}

/// Writes the fresh package's skeleton beside its manifest: the entry,
/// one example test below `tests/`, the `.gitignore`, the README. Only
/// `new` calls it — the directory is fresh, so no write can collide —
/// and every write names its path on failure.
///
/// # Errors
///
/// A write the platform refuses.
fn write_skeleton(dir: &Path, name: &str) -> Result<()> {
    let tests = dir.join("tests");
    fs::create_dir_all(&tests).with_context(|| format!("creating {}", tests.display()))?;
    let readme = skeleton_readme(name);
    let files: [(&str, &str); 4] = [
        ("main.ds", SKELETON_ENTRY),
        ("tests/example.ds", SKELETON_TEST),
        (".gitignore", SKELETON_GITIGNORE),
        ("README.md", readme.as_str()),
    ];
    for (path, text) in files {
        let file = dir.join(path);
        fs::write(&file, text).with_context(|| format!("writing {}", file.display()))?;
    }
    Ok(())
}

/// Writes one manifest's canonical bytes as the directory's ds.pkg,
/// creating the file only when none is there — the verbs never
/// overwrite a manifest.
///
/// # Errors
///
/// A manifest already at the path, and a write the platform refuses.
pub(crate) fn write_manifest(dir: &Path, manifest: &Manifest) -> Result<()> {
    let path = dir.join(MANIFEST_FILE);
    let opened = OpenOptions::new().write(true).create_new(true).open(&path);
    let mut file = match opened {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            bail!(
                "`{}` already holds a ds.pkg; the scaffolding verbs never overwrite a manifest",
                dir.display()
            );
        },
        Err(error) => {
            return Err(error).with_context(|| format!("writing {}", path.display()));
        },
    };
    file.write_all(manifest.to_text().as_bytes())
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}
