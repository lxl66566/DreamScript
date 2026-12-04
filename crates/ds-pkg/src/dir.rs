//! A package read from a directory: the member walk below a root and
//! the directory-shaped package build. The walk admits every `.ds`
//! source below the root — real subdirectories recurse while directory
//! links (junctions and symlinks) never expand, and a `.ds` link joins
//! the walk only when its canonical target stays a file inside the root
//! — so the member set is a deterministic function of the worktree,
//! and a link can neither loop the walk back into the tree nor pull
//! directories in from outside it. The build frames the same canonical
//! bundle `ds save` lands, so a directory and its saved twin share one
//! content identity by construction — the identity a path dep's
//! resolution keys the store with. A member the compile cannot read as
//! source text refuses the build naming that member, since no bundle
//! carrying one ever serves.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use ds_diag::FileId;

use crate::{
    manifest::Manifest,
    package::{BundleError, Package},
};

/// The manifest's on-disk file name inside a package root.
pub const MANIFEST_FILE: &str = "ds.pkg";

/// The canonical spelling of `path` in the bare form callers build and
/// print: Windows canonicalization answers a verbatim-prefixed disk
/// shape that never equals the plain spelling a manifest's relative
/// join reaches, so that prefix is stripped back (a verbatim UNC row
/// re-joins as the ordinary UNC shape). A directory the platform will
/// not resolve keeps the lexical spelling.
#[must_use]
pub fn canonicalize_bare(path: &Path) -> PathBuf {
    strip_verbatim(path.canonicalize().unwrap_or_else(|_| path.to_path_buf()))
}

/// Windows strip: the verbatim disk prefix drops, a verbatim UNC row
/// re-joins as the ordinary UNC shape.
#[cfg(target_os = "windows")]
fn strip_verbatim(canonical: PathBuf) -> PathBuf {
    const PREFIX: &str = "\\\\?\\";
    const UNC: &str = "UNC\\";
    const UNC_PATH: &str = "\\\\";
    let Some(text) = canonical.as_os_str().to_str() else {
        return canonical;
    };
    let Some(rest) = text.strip_prefix(PREFIX) else {
        return canonical;
    };
    if let Some(share) = rest.strip_prefix(UNC) {
        return PathBuf::from(format!("{UNC_PATH}{share}"));
    }
    let bytes = rest.as_bytes();
    if bytes.first().is_some_and(u8::is_ascii_alphabetic) && bytes.get(1) == Some(&b':') {
        return PathBuf::from(rest);
    }
    canonical
}

#[cfg(not(target_os = "windows"))]
fn strip_verbatim(canonical: PathBuf) -> PathBuf {
    canonical
}

/// Why a directory walk or a directory-shaped package build refuses.
#[derive(Debug, thiserror::Error)]
pub enum DirError {
    /// The root itself does not read as a directory.
    #[error("the package root {} is not a directory", path.display())]
    NotDirectory {
        /// The offending path.
        path: PathBuf,
    },
    /// No `ds.pkg` manifest below the root.
    #[error("the package root {} holds no ds.pkg manifest", path.display())]
    MissingManifest {
        /// The root's path.
        path: PathBuf,
    },
    /// The root, a directory, or an entry the platform refused to read;
    /// `path` names it.
    #[error("reading {}: {source}", path.display())]
    Read {
        /// The offending path.
        path: PathBuf,
        /// The platform's refusal.
        source: std::io::Error,
    },
    /// The manifest below the root does not read (the platform refused
    /// it, or its bytes are not UTF-8 text).
    #[error("reading {}: {source}", path.display())]
    ManifestText {
        /// The manifest's path.
        path: PathBuf,
        /// The platform's refusal.
        source: std::io::Error,
    },
    /// The manifest below the root does not parse; the drift messages
    /// ride verbatim.
    #[error(
        "the manifest at {} does not parse: {}",
        path.display(),
        messages.join("; ")
    )]
    ManifestDrift {
        /// The manifest's path.
        path: PathBuf,
        /// Every drift message the parse reported.
        messages: Vec<String>,
    },
    /// A member below the root does not read.
    #[error("reading {}: {source}", path.display())]
    MemberRead {
        /// The member's path.
        path: PathBuf,
        /// The platform's refusal.
        source: std::io::Error,
    },
    /// A member's bytes are not UTF-8 source text; `path` is the
    /// member's bundle-relative spelling.
    #[error("package member `{path}` is not UTF-8 source text")]
    MemberText {
        /// The offending member's path.
        path: String,
    },
    /// The bundle the directory shaped refuses to build (no source
    /// member, a reserved path, a member path outside the grammar).
    #[error(transparent)]
    Bundle(#[from] BundleError),
}

/// Every `.ds` source below one root the member grammar admits: real
/// subdirectories recurse while directory links (junctions and
/// symlinks) never expand — the entry's own metadata decides, so a link
/// can neither loop the walk back into the tree nor pull directories in
/// from outside it — and a `.ds` link joins the walk only when its
/// canonical target stays a file inside the root. A canonical visited
/// set backs the same real directory walking twice. The answer's order
/// is the platform's read order; the member set is the deterministic
/// part, and every consumer frames it in ascending path order.
///
/// # Errors
///
/// A root that reads as something other than a directory
/// ([`DirError::NotDirectory`]) and an unreadable root or directory
/// entry ([`DirError::Read`]).
pub fn walk_sources(root: &Path) -> Result<Vec<PathBuf>, DirError> {
    check_root(root)?;
    let inside = root
        .canonicalize()
        .map_err(|source| read_refusal(root, source))?;
    let mut visited = HashSet::new();
    let mut sources = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        // The visited key is the directory's canonical form, so the
        // backstop holds whatever spelling the walk reached it by.
        let key = dir.canonicalize().unwrap_or_else(|_| dir.clone());
        if !visited.insert(key) {
            continue;
        }
        for entry in fs::read_dir(&dir).map_err(|source| read_refusal(&dir, source))? {
            let entry = entry.map_err(|source| read_refusal(&dir, source))?;
            let path = entry.path();
            let file_type = entry
                .file_type()
                .map_err(|source| read_refusal(&path, source))?;
            // The link's own metadata (no follow): a junction or a
            // directory symlink is not `is_dir` here, so it never
            // enters the stack and its target never doubles the walk.
            if file_type.is_dir() {
                // The package's own `tests/` directory is not package
                // members: each .ds file below it is an independent
                // `ds test` entry, never a sibling the namespace composes.
                if dir == root && path.file_name().is_some_and(|name| name == "tests") {
                    continue;
                }
                stack.push(path);
                continue;
            }
            if path.extension().and_then(|ext| ext.to_str()) != Some("ds") {
                continue;
            }
            if file_type.is_symlink() && !link_resolves_inside(&path, &inside) {
                continue;
            }
            sources.push(path);
        }
    }
    Ok(sources)
}

/// Whether a `.ds` link's canonical target is a file below `inside`.
fn link_resolves_inside(link: &Path, inside: &Path) -> bool {
    link.canonicalize()
        .is_ok_and(|target| target.is_file() && target.strip_prefix(inside).is_ok())
}

/// The root guard both doors share: a root the platform will not stat is
/// its own refusal, a root that stats as something other than a
/// directory is [`DirError::NotDirectory`] rather than the manifest
/// read's `Not a directory`.
fn check_root(root: &Path) -> Result<(), DirError> {
    let metadata = fs::metadata(root).map_err(|source| read_refusal(root, source))?;
    if metadata.is_dir() {
        return Ok(());
    }
    Err(DirError::NotDirectory {
        path: root.to_path_buf(),
    })
}

/// The [`DirError::Read`] refusal for `path`, the platform's error
/// carried verbatim.
fn read_refusal(path: &Path, source: std::io::Error) -> DirError {
    DirError::Read {
        path: path.to_path_buf(),
        source,
    }
}

/// The package one directory shapes: the manifest below it plus every
/// member the walk admits, each keyed by its `/`-separated path
/// relative to the directory, framed as the canonical bundle.
///
/// # Errors
///
/// A root that reads as something other than a directory
/// ([`DirError::NotDirectory`]), a root holding no manifest
/// ([`DirError::MissingManifest`]), an unreadable manifest or member, a
/// manifest that does not parse ([`DirError::ManifestDrift`]), a member
/// whose bytes are not UTF-8 source text ([`DirError::MemberText`]),
/// and every framing refusal [`DirError::Bundle`] names.
pub fn dir_package(dir: &Path) -> Result<Package, DirError> {
    check_root(dir)?;
    let manifest_path = dir.join(MANIFEST_FILE);
    let text = fs::read_to_string(&manifest_path).map_err(|source| {
        if source.kind() == std::io::ErrorKind::NotFound {
            return DirError::MissingManifest {
                path: dir.to_path_buf(),
            };
        }
        DirError::ManifestText {
            path: manifest_path.clone(),
            source,
        }
    })?;
    let manifest =
        Manifest::parse(&text, FileId::new(0)).map_err(|diags| DirError::ManifestDrift {
            path: manifest_path,
            messages: diags.iter().map(|diag| diag.message.clone()).collect(),
        })?;
    let mut sources = Vec::new();
    for path in walk_sources(dir)? {
        let relative = path
            .strip_prefix(dir)
            .expect("the walk started at the directory");
        let member = relative
            .components()
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        let bytes = fs::read(&path).map_err(|source| DirError::MemberRead {
            path: path.clone(),
            source,
        })?;
        if std::str::from_utf8(&bytes).is_err() {
            return Err(DirError::MemberText { path: member });
        }
        sources.push((member, bytes));
    }
    Ok(Package::new(&manifest, sources)?)
}
