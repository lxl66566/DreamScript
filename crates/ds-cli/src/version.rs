//! The build identity a binary carries, and the fold a working tree answers
//! now. `ds --version` prints the baked digest (`DS_BUILD_ID`, the same digest
//! the dsmod header and the script-cache key fold) as `build=<digest>`, and
//! the hidden `ds build-id <root>` re-folds the tree's current bytes, so the
//! bench harnesses compare two identities instead of walking source mtimes.

use std::{path::PathBuf, process::ExitCode};

use clap::Args;

// The build script's own input set: the fold, and the watch spellings only
// the build script emits, so the bin reads a field it never uses.
#[allow(dead_code)]
#[path = "../build_inputs.rs"]
mod build_inputs;

/// The `--version` line: the crate version plus the baked digest. A packaged
/// build folds no identity and answers the version alone, which the harnesses
/// refuse as an unidentifiable subject.
pub const VERSION_LINE: &str = if env!("DS_BUILD_ID").is_empty() {
    env!("CARGO_PKG_VERSION")
} else {
    concat!(env!("CARGO_PKG_VERSION"), " build=", env!("DS_BUILD_ID"))
};

/// `ds build-id`: a workspace root's current identity.
#[derive(Debug, Args)]
pub struct BuildIdArgs {
    /// The workspace root holding `crates/ds-cli` and the folded crates
    #[arg(default_value = ".")]
    pub root: PathBuf,
}

/// Prints the digest a fresh fold of the tree answers. A root that is not a
/// workspace refuses: the fold cannot complete, and an empty answer would read
/// as a matching identity.
pub fn build_id(args: &BuildIdArgs) -> ExitCode {
    let entry = args
        .root
        .join("crates")
        .join("ds-cli")
        .join("src")
        .join("main.rs");
    if !entry.is_file() {
        eprintln!(
            "ds build-id: {} is not a workspace root (no crates/ds-cli/src/main.rs)",
            args.root.display()
        );
        return ExitCode::FAILURE;
    }
    let manifest = args.root.join("crates").join("ds-cli");
    match build_inputs::fold_build_id(&manifest) {
        Some(id) => {
            println!("{id}");
            ExitCode::SUCCESS
        },
        None => {
            eprintln!(
                "ds build-id: {} folds no identity (a bytecode crate's tree or the lock is absent)",
                args.root.display()
            );
            ExitCode::FAILURE
        },
    }
}
