//! DreamScript's FFI substrate: binding a native library's C
//! symbols with no loader dependency — the OS primitives called raw
//! (dlopen/dlsym over the platform libc, LoadLibraryW/GetProcAddress
//! over kernel32), cfg-split per platform — and enumerating a library's
//! exported C symbols by reading its export table (PE and ELF64)
//! straight off the bytes, each row carrying the callable/object kind
//! its object format records. The packages store's artifact segment serves
//! the libraries: one content-addressed file per installed artifact, and
//! the caller hands that path to the loader.
//!
//! The marshaling face: a `string`/`bytes` parameter as its call-scoped
//! (pointer, length) word pair, a `string`/`bytes` return as the pair
//! the callee answers (the interpreter copies the bytes out of the
//! callee's buffer at the copy-out, which runs after the callee returned,
//! so the buffer must stay live that long and a repeated answer may reuse
//! it), a unit return as the absent word — the face the language side
//! consumes, the lowering seam admitting the pair and unit-return shapes
//! and the VM stage marshaling each staged word per its own kind onto it,
//! a signature past the fast-path word boundary riding libffi's CIF path.
//! Its ABI contract clauses, holding from the first bound library: a bound
//! extern means panic=abort (a foreign panic cannot unwind through the
//! interpreter), and a blocking foreign call pins its fiber
//! (cancellation is observed only at VM re-entry). An opaque linear handle
//! rides one GP key word, the encoding `int` already spells, so this face
//! carries no handle-ness and the ownership is the declaration's alone.
//!
//! A pair answer names a buffer the interpreter reads after the callee has
//! returned, so the buffer must outlive the call: a callee answering a
//! pointer into its own stack frame hands the copy-out dead memory and the
//! answer arrives as silent garbage with no trap possible — the FFI return
//! protocol cannot see the callee's storage class, so this is a callee bug
//! the face documents rather than guards.

mod exports;
mod marshal;
mod sys;
mod word;

pub use exports::{Export, ExportError, ExportKind, enumerate, exports};
pub use marshal::{Answer, Arg, MAX_ANSWER_BYTES, MAX_PARAMS, MarshalError, Param, Ret, Sig};
pub use sys::LoadError;

/// A symbol over a raw address, the unit tests' construction seam (a
/// live symbol always arrives through [`Library::symbol`], whose handle
/// keeps the address valid).
#[cfg(test)]
pub(crate) fn test_symbol(address: usize) -> Symbol {
    Symbol { address }
}

/// One loaded native library: a load reference over the platform loader
/// (an owned reference for [`Library::open`], a borrowed one for the
/// process handle) released on drop, with symbol lookup by C name.
#[derive(Debug)]
pub struct Library {
    handle: sys::RawHandle,
}

impl Library {
    /// Loads a library by path, owning the load reference.
    ///
    /// # Errors
    ///
    /// [`LoadError::Open`] when the platform loader refuses the path —
    /// a missing file, a foreign architecture, a format the host cannot
    /// map; the loader's own message rides along.
    pub fn open(path: &std::path::Path) -> Result<Self, LoadError> {
        sys::open(path).map(|handle| Self { handle })
    }

    /// This process's own handle, borrowed: the image stays loaded
    /// whatever the drop does, so the lookup face alone is served — the
    /// portable target the loading layer's tests pin.
    ///
    /// # Errors
    ///
    /// [`LoadError::Open`] when the loader refuses the process handle.
    pub fn this_process() -> Result<Self, LoadError> {
        sys::this_process().map(|handle| Self { handle })
    }

    /// One named symbol's address, `None` when the library does not
    /// export the name. A name with an interior NUL cannot spell a C
    /// symbol and names nothing; every other name reaches the loader as
    /// its own bytes. The loader answers addresses alone and carries no
    /// symbol kind — the callable/object fact lives in the export table
    /// the reader reads, and the bound module records it where the bytes
    /// and the live loader meet. The address stays valid
    /// only while this library stays loaded — see [`Symbol`]'s contract
    /// before holding one past a drop.
    #[must_use]
    pub fn symbol(&self, name: &str) -> Option<Symbol> {
        self.handle.symbol(name).map(|address| Symbol { address })
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // the borrowed process handle releases nothing; an owned
        // reference decrements its load count
        self.handle.release();
    }
}

/// One bound symbol: its address alone, the shape the marshaling face
/// transmutes into a typed call. The address points into the loaded
/// image of the [`Library`] that resolved it, so it stays valid only
/// while that library stays loaded — dropping the library releases the
/// load reference (dlclose / FreeLibrary) and can unload the image.
/// The lookup cannot tie the word to the library's borrow: the one
/// in-tree holder, ds-vm's `BoundModule`, owns the library and its
/// symbol table in one value and reads addresses only while it lives,
/// the discipline every later holder must keep.
#[derive(Clone, Copy, Debug)]
pub struct Symbol {
    address: usize,
}

impl Symbol {
    /// The symbol's address.
    #[must_use]
    pub fn address(self) -> usize {
        self.address
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{ExportError, Library, enumerate};

    /// A missing path refuses, the error naming the path.
    #[test]
    fn opening_a_missing_path_refuses() {
        let missing = PathBuf::from("no-such-directory/no-such-library");
        let error = Library::open(&missing).expect_err("the loader refuses a missing path");
        assert!(
            error.to_string().contains("no-such-library"),
            "the refusal names the path: {error}"
        );
    }

    /// The process handle acquires on every platform and drops without
    /// freeing the running image.
    #[test]
    fn the_process_handle_acquires() {
        let process = Library::this_process().expect("the loader hands the process handle");
        drop(process);
        // a second acquisition after the borrowed handle's drop still
        // answers: the image was never released
        Library::this_process().expect("the process handle survives its drop");
    }

    #[cfg(windows)]
    #[test]
    fn a_system_library_loads_and_answers_symbol_lookups() {
        let kernel32 = Library::open(std::path::Path::new("kernel32.dll"))
            .expect("kernel32 is loaded in every Windows process");
        assert!(
            kernel32.symbol("LoadLibraryW").is_some(),
            "kernel32 exports its own loader entry"
        );
        assert!(
            kernel32.symbol("ds_no_such_symbol").is_none(),
            "a name nothing exports answers None"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_process_handle_answers_symbol_lookups() {
        let process = Library::this_process().expect("the loader hands the process handle");
        assert!(
            process.symbol("malloc").is_some(),
            "the platform libc's allocator is a global symbol of the process"
        );
        assert!(
            process.symbol("ds_no_such_symbol").is_none(),
            "a name nothing exports answers None"
        );
    }

    /// Garbage bytes refuse by format, never by panic: the empty file,
    /// the truncated magic, and a Mach-O magic each name their refusal.
    #[test]
    fn enumeration_refuses_unrecognized_bytes() {
        assert!(matches!(enumerate(&[]), Err(ExportError::UnknownFormat)));
        assert!(matches!(
            enumerate(b"MZ"),
            Err(ExportError::Malformed { .. })
        ));
        assert!(matches!(
            enumerate(&[0x7f, b'E', b'L', b'F']),
            Err(ExportError::Malformed { .. })
        ));
        // a 64-bit little-endian Mach-O header whose command count runs
        // past the image refuses inside its own leg
        assert!(matches!(
            enumerate(&[0xcf, 0xfa, 0xed, 0xfe, 0, 0, 0, 0]),
            Err(ExportError::Malformed { .. })
        ));
        // the big-endian and 32-bit magics keep a named refusal
        assert!(matches!(
            enumerate(&[0xfe, 0xed, 0xfa, 0xce, 0, 0]),
            Err(ExportError::MachOUnsupported { .. })
        ));
    }
}
