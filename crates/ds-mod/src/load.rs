//! File loader: `fs::read` plus the validating reader over the copied
//! bytes, the one entry a cache hit takes.

use std::{fs, io, path::Path};

use crate::{header::TargetClass, module::Module, read::ReadError};

/// Failures of loading a dsmod file: I/O errors plus every format error.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// Reading the file failed.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// The file's bytes are not a valid dsmod module, or not one the
    /// loading tier asked for.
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

/// Like [`read_file`], then refuses an artifact whose target class is not
/// the one `expected` names: the loading tier is the one authority on the
/// class its cache segment serves, and the segment's name alone cannot
/// guard it — a foreign-class artifact that lands under the segment (a
/// hostile writer, a future tier reusing the directory, a copied cache
/// root) otherwise parses clean and installs as if it were the tier's own.
/// The refusal names both classes (DS4031); the stored source hash pins
/// content, never the class.
///
/// # Errors
///
/// Returns every [`LoadError`] [`read_file`] returns, plus
/// [`LoadError::Format`] carrying [`ReadError::TargetClassMismatch`] when
/// the artifact's class disagrees with `expected`.
pub fn read_file_expecting(path: &Path, expected: &TargetClass) -> Result<Module, LoadError> {
    let module = read_file(path)?;
    if module.target() != expected {
        return Err(ReadError::TargetClassMismatch {
            stored: module.target().clone(),
            expected: expected.clone(),
        }
        .into());
    }
    Ok(module)
}
