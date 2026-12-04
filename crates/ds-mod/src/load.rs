//! File loader: `fs::read` plus the validating reader over the copied
//! bytes, the one entry a cache hit takes.

use std::{fs, io, path::Path};

use crate::{module::Module, read::ReadError};

/// Failures of loading a dsmod file: I/O errors plus every format error.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// Reading the file failed.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// The file's bytes are not a valid dsmod module.
    #[error(transparent)]
    Format(#[from] ReadError),
}

/// Reads `path` and parses the module from its bytes.
///
/// # Errors
///
/// Returns [`LoadError::Io`] for a read failure and
/// [`LoadError::Format`] with the first structural [`ReadError`] found.
pub fn read_file(path: &Path) -> Result<Module, LoadError> {
    Ok(crate::read(&fs::read(path)?)?)
}
