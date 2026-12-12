//! The fsys natives: the fsys half of the platform ABI's fixed op
//! table — the handle face (`open_file`, `read_raw`, `close_raw`) and
//! the path round (`mkdir`, `remove`), the raw seams the
//! stdlib's ds-source file face wraps (`open_file` answers the
//! package-owned `file_handle` struct's one inline word directly;
//! `read_raw`/`close_raw` take the handle word, because a native call
//! cannot borrow a deinit-carrying struct argument). The handle's word
//! is the table key, never the OS's own descriptor.
//!
//! # Handle lifetime
//!
//! The handle table is VM state, not heap state: the native calling
//! convention hands a body exactly two host references (the object
//! store, the output sink), so the table rides the sink the VM owns —
//! the same lifetime rule as the net natives' connection table, and the
//! sink's drop closes every file still open when the VM goes away.
//! `open_file` answers a monotonic `i64` handle; handles are never reused,
//! so a closed (or never-opened) id names no file and every later
//! native on it answers `io_err` naming the handle.
//!
//! `close_raw` is total and idempotent: an unknown handle is a no-op,
//! not an error. The deinit pairing needs that contract — the `file_handle`
//! value's own scope exit fires its deinit on the fd word even after
//! the owner closed the handle explicitly, and a second close must not
//! turn a clean scope exit into a halt.
//!
//! # The read contract
//!
//! `read_raw` reads exactly `n` bytes: a short read (fewer than `n`
//! bytes left) answers `io_err`, never a partial list. `n` is capped at
//! 1 MiB per call like the net reads — a larger request streams across
//! calls, and a cap-sized refusal is the honest answer over a silent
//! clamp (the name promises exactness).
//!
//! # The write contract
//!
//! `open_write` is the read open's write-mode twin: create or truncate,
//! the handle entering the same table (one entry, one lifetime, the
//! closing deinit pairing with the idempotent `close_raw`). `write_raw`
//! drains the bytes whole at the handle's position, `flush_raw` is the
//! face's buffer seam (the unbuffered file's no-op, kept for the face's
//! shape), and `seek_raw` positions absolutely from the start, answering
//! the new offset — incremental log and data file writing composes from
//! these over the linear-handle discipline. Each failure lands on its
//! `io_err` class like every fsys native.
//!
//! # The path round
//!
//! `mkdir` creates one directory, a single level (a missing parent is
//! `not_found`, an existing entry `already_exists` — the branchable
//! outcome); `remove` removes one entry, whatever it is — a file or a
//! link over `remove_file`, a directory over the empty-only
//! `remove_dir` (a non-empty directory refuses on the `io_other` floor,
//! the walk over `fs_list` emptying it first). Each failure lands on its
//! `io_err` class like every fsys native.
//!
//! # The path facts
//!
//! `fs_sep` answers the host's own path separator (the one fact no
//! ds-source composition can answer — the stdlib's fs member composes
//! its string-in/string-out path members over it); `fs_is_dir` is the
//! existence check's twin (the stat the honest face — the `fs_list`
//! probe's failure classes cannot tell an unreadable file from an
//! unreadable directory); `fs_rename` moves one entry (the OS's own
//! semantics: an existing destination file replaced, never a directory);
//! `fs_cwd` answers the process's working directory, its failure — which
//! names no path — folding onto the `io_other` floor with the OS
//! message.

use std::{fs::File, io};

use crate::{
    native::{
        NativeResult, OutputSink, PLATFORM_IO_OK, PLATFORM_IO_OTHER, i64_arg, io_err, ref_arg,
    },
    object::Heaps,
    value::Value,
    vm::Trap,
};

/// The per-call byte cap of `read_exact` (the net reads' cap).
pub const READ_CAP: i64 = 1024 * 1024;

/// The VM-side file-handle table: the files `open_file` opens, keyed by the
/// monotonic handle ids it hands out. VM state, not heap state: the
/// table rides the output sink, and dropping it closes every file
/// still open. The opened path rides each entry so read errors name
/// the file like the path-taking natives do.
#[derive(Debug, Default)]
pub(crate) struct Files {
    entries: Vec<(i64, File, String)>,
    next_id: i64,
}

impl Files {
    /// Registers `file` (opened at `path`) and answers its handle.
    fn register(&mut self, file: File, path: String) -> i64 {
        let id = self.next_id;
        self.next_id = id + 1;
        self.entries.push((id, file, path));
        id
    }

    /// The open entry of `handle`, `None` when the table holds none.
    fn entry(&mut self, handle: i64) -> Option<&mut (i64, File, String)> {
        self.entries.iter_mut().find(|(id, ..)| *id == handle)
    }

    /// Reads exactly `buf.len()` bytes from `handle`'s file.
    fn read_exact(&mut self, handle: i64, buf: &mut [u8]) -> io::Result<()> {
        use std::io::Read as _;
        let (_, file, _) = self.entry(handle).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, format!("unknown handle {handle}"))
        })?;
        file.read_exact(buf)
    }

    /// Opens `path` create-or-truncate for writing (the read open's
    /// write-mode twin, cross-platform over the std open options).
    fn open_write(path: &str) -> io::Result<File> {
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(path)
    }

    /// Drains `bytes` whole into `handle`'s file at its position.
    fn write_exact(&mut self, handle: i64, bytes: &[u8]) -> io::Result<()> {
        use std::io::Write as _;
        let (_, file, _) = self.entry(handle).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, format!("unknown handle {handle}"))
        })?;
        file.write_all(bytes)
    }

    /// Drains `handle`'s writer buffers.
    fn flush(&mut self, handle: i64) -> io::Result<()> {
        use std::io::Write as _;
        let (_, file, _) = self.entry(handle).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, format!("unknown handle {handle}"))
        })?;
        file.flush()
    }

    /// Positions `handle`'s file absolutely from the start, answering
    /// the new offset.
    fn seek(&mut self, handle: i64, pos: u64) -> io::Result<u64> {
        use std::io::Seek as _;
        let (_, file, _) = self.entry(handle).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, format!("unknown handle {handle}"))
        })?;
        file.seek(io::SeekFrom::Start(pos))
    }

    /// Removes `handle`'s entry, closing the file; an unknown handle is
    /// a no-op (the idempotent close contract).
    fn close(&mut self, handle: i64) {
        self.entries.retain(|(id, ..)| *id != handle);
    }
}

/// `open_file(path: string) -> file_handle | io_err`: opens `path` for reading and
/// answers the fresh handle's one inline word (the table key) as the
/// fallible span's success payload, the span's failure side its io class.
pub(crate) fn open_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let path = heaps.str_at(ref_arg(args, 0)?)?.to_owned();
    Ok(match File::open(&path) {
        Ok(file) => {
            let handle = out.files().register(file, path.clone());
            NativeResult::Tag {
                tag: PLATFORM_IO_OK,
                payload: Value::I64(handle),
            }
        },
        Err(err) => io_err(heaps, "open", &path, &err),
    })
}

/// `read_raw(fd: int, n: int) -> bytes | io_err`: the raw read seam
/// the stdlib's ds-source `read_exact` handler wraps — reads exactly `n`
/// bytes from the handle and answers the fresh byte string.
pub(crate) fn read_raw_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let handle = i64_arg(args, 0)?;
    let n = i64_arg(args, 1)?;
    let entry_path = out.files().entry(handle).map(|(_, _, path)| path.clone());
    let Some(path) = entry_path else {
        return Ok(io_err_text(
            heaps,
            "read_raw",
            "unknown handle",
            &format!("handle {handle}"),
        ));
    };
    if n < 0 {
        return Ok(io_err_text(heaps, "read_raw", &path, "negative length"));
    }
    if n > READ_CAP {
        return Ok(io_err_text(
            heaps,
            "read_raw",
            &path,
            "over the 1 MiB per-call cap (stream across calls)",
        ));
    }
    let mut buf = vec![0u8; usize::try_from(n).expect("n fits usize")];
    if let Err(err) = out.files().read_exact(handle, &mut buf) {
        return Ok(io_err(heaps, "read_raw", &path, &err));
    }
    Ok(NativeResult::Tag {
        tag: PLATFORM_IO_OK,
        payload: heaps.new_bytes(buf.into_boxed_slice()),
    })
}

/// `close_raw(fd: int) -> ()`: the raw close seam the stdlib's
/// ds-source `close_file` handler and the `file_handle` struct's deinit call —
/// removes the handle, closing the file. Total and idempotent: an
/// unknown handle is a no-op.
#[allow(clippy::unnecessary_wraps)]
pub(crate) fn close_raw_fn(
    _heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    if let Value::I64(handle) = args.first().copied().unwrap_or(Value::I64(0)) {
        out.files().close(handle);
    }
    // the inert unit word
    Ok(NativeResult::Word(Value::I64(0)))
}

/// `open_write(path: string) -> file_handle | io_err`: opens `path`
/// create-or-truncate for writing and answers the fresh handle's one
/// inline word (the table key) as the fallible span's success payload,
/// the span's failure side its io class — the write-mode twin of the
/// read open, the same table and lifetime.
pub(crate) fn open_write_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let path = heaps.str_at(ref_arg(args, 0)?)?.to_owned();
    Ok(match Files::open_write(&path) {
        Ok(file) => {
            let handle = out.files().register(file, path.clone());
            NativeResult::Tag {
                tag: PLATFORM_IO_OK,
                payload: Value::I64(handle),
            }
        },
        Err(err) => io_err(heaps, "open_write", &path, &err),
    })
}

/// `write_raw(fd: int, data: bytes) -> () | io_err`: the raw write seam
/// the stdlib's ds-source `write_exact` handler wraps — drains the
/// bytes whole at the handle's position.
pub(crate) fn write_raw_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let handle = i64_arg(args, 0)?;
    let data = heaps.bytes_at(ref_arg(args, 1)?)?.to_vec();
    let entry_path = out.files().entry(handle).map(|(_, _, path)| path.clone());
    let Some(path) = entry_path else {
        return Ok(io_err_text(
            heaps,
            "write_raw",
            "unknown handle",
            &format!("handle {handle}"),
        ));
    };
    match out.files().write_exact(handle, &data) {
        // the payload word is the inert unit word, like mkdir's
        Ok(()) => Ok(NativeResult::Tag {
            tag: PLATFORM_IO_OK,
            payload: Value::I64(0),
        }),
        Err(err) => Ok(io_err(heaps, "write_raw", &path, &err)),
    }
}

/// `flush_raw(fd: int) -> () | io_err`: the face's buffer seam over the
/// unbuffered file — a no-op drain the discipline keeps.
pub(crate) fn flush_raw_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let handle = i64_arg(args, 0)?;
    let entry_path = out.files().entry(handle).map(|(_, _, path)| path.clone());
    let Some(path) = entry_path else {
        return Ok(io_err_text(
            heaps,
            "flush_raw",
            "unknown handle",
            &format!("handle {handle}"),
        ));
    };
    match out.files().flush(handle) {
        Ok(()) => Ok(NativeResult::Tag {
            tag: PLATFORM_IO_OK,
            payload: Value::I64(0),
        }),
        Err(err) => Ok(io_err(heaps, "flush_raw", &path, &err)),
    }
}

/// `seek_raw(fd: int, pos: int) -> int | io_err`: positions the handle
/// absolutely from the start and answers the new offset; a negative
/// position refuses over the `io_other` floor (no offset exists left of
/// the start).
pub(crate) fn seek_raw_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let handle = i64_arg(args, 0)?;
    let pos = i64_arg(args, 1)?;
    let entry_path = out.files().entry(handle).map(|(_, _, path)| path.clone());
    let Some(path) = entry_path else {
        return Ok(io_err_text(
            heaps,
            "seek_raw",
            "unknown handle",
            &format!("handle {handle}"),
        ));
    };
    if pos < 0 {
        return Ok(io_err_text(heaps, "seek_raw", &path, "negative offset"));
    }
    let pos = u64::try_from(pos).expect("the non-negative offset fits u64");
    match out.files().seek(handle, pos) {
        // no filesystem carries an offset past i64::MAX
        Ok(at) => Ok(NativeResult::Tag {
            tag: PLATFORM_IO_OK,
            payload: Value::I64(i64::try_from(at).expect("the offset fits i64")),
        }),
        Err(err) => Ok(io_err(heaps, "seek_raw", &path, &err)),
    }
}

/// A `read_exact` failure whose text is not an OS error (the guards and
/// the unknown-handle refusal): no kind names it, so it folds into the
/// `io_other` floor.
fn io_err_text(heaps: &mut Heaps, op: &str, path: &str, detail: &str) -> NativeResult {
    NativeResult::Tag {
        tag: PLATFORM_IO_OTHER,
        payload: heaps.new_str(format!("{op} {path}: {detail}")),
    }
}

/// `mkdir(path: string) -> () | io_err`: creates one directory, a
/// single level (a missing parent is `not_found`, an existing entry
/// `already_exists`).
pub(crate) fn mkdir_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let path = heaps.str_at(ref_arg(args, 0)?)?.to_owned();
    Ok(match std::fs::create_dir(&path) {
        // the payload word is the inert unit word
        Ok(()) => NativeResult::Tag {
            tag: PLATFORM_IO_OK,
            payload: Value::I64(0),
        },
        Err(err) => io_err(heaps, "mkdir", &path, &err),
    })
}

/// `fs_sep() -> string`: the host's own path separator — `/` on unix,
/// `\` on windows — the one platform fact the ds-source path face
/// composes its string-in/string-out members over.
#[allow(clippy::unnecessary_wraps)]
pub(crate) fn fs_sep_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    _args: &[Value],
) -> Result<NativeResult, Trap> {
    let sep = if cfg!(windows) { "\\" } else { "/" };
    Ok(NativeResult::Word(heaps.new_str(sep.to_owned())))
}

/// `fs_is_dir(path: string) -> bool | io_err`: the existence check's
/// twin — a path the process can stat answers its directory-ness (a
/// symlink followed), an absent path the false side, every other stat
/// failure its io_err class (the `fs_list` probe cannot honestly
/// discriminate here: an unreadable file and an unreadable directory
/// land on different failure shapes per host).
pub(crate) fn fs_is_dir_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let path = heaps.str_at(ref_arg(args, 0)?)?.to_owned();
    Ok(match std::fs::metadata(&path) {
        Ok(meta) => NativeResult::Tag {
            tag: PLATFORM_IO_OK,
            payload: Value::Bool(meta.is_dir()),
        },
        Err(err) if err.kind() == io::ErrorKind::NotFound => NativeResult::Tag {
            tag: PLATFORM_IO_OK,
            payload: Value::Bool(false),
        },
        Err(err) => io_err(heaps, "fs_is_dir", &path, &err),
    })
}

/// `fs_rename(from: string, to: string) -> () | io_err`: moves one
/// entry over the OS's own rename — an existing destination file
/// replaced, never a directory (the non-empty and cross-linkage
/// refusals folding onto the `io_other` floor). The path classes name
/// the source they failed on (a missing source the rename's own
/// refusal).
pub(crate) fn fs_rename_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let from = heaps.str_at(ref_arg(args, 0)?)?.to_owned();
    let to = heaps.str_at(ref_arg(args, 1)?)?.to_owned();
    Ok(match std::fs::rename(&from, &to) {
        // the payload word is the inert unit word
        Ok(()) => NativeResult::Tag {
            tag: PLATFORM_IO_OK,
            payload: Value::I64(0),
        },
        Err(err) => io_err(heaps, "fs_rename", &from, &err),
    })
}

/// `fs_cwd() -> string | io_err`: the process's working directory,
/// native spelling as the host answers it. The failure names no path,
/// so every class folds onto the `io_other` floor with the OS message.
#[allow(clippy::unnecessary_wraps)]
pub(crate) fn fs_cwd_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    _args: &[Value],
) -> Result<NativeResult, Trap> {
    Ok(match std::env::current_dir() {
        Ok(dir) => NativeResult::Tag {
            tag: PLATFORM_IO_OK,
            payload: heaps.new_str(dir.to_string_lossy().into_owned()),
        },
        Err(err) => NativeResult::Tag {
            tag: PLATFORM_IO_OTHER,
            payload: heaps.new_str(format!("fs_cwd: {err}")),
        },
    })
}

/// `remove(path: string) -> () | io_err`: removes one entry, whatever
/// it is — the entry itself decides the pair (never a followed link:
/// a link goes over `remove_file` whatever it names), a directory over
/// the empty-only `remove_dir`.
pub(crate) fn remove_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let path = heaps.str_at(ref_arg(args, 0)?)?.to_owned();
    let removed = match std::fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_dir() => std::fs::remove_dir(&path),
        Ok(_) => std::fs::remove_file(&path),
        Err(err) => Err(err),
    };
    Ok(match removed {
        Ok(()) => NativeResult::Tag {
            tag: PLATFORM_IO_OK,
            payload: Value::I64(0),
        },
        Err(err) => io_err(heaps, "remove", &path, &err),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::{
        PLATFORM_IO_ALREADY_EXISTS, PLATFORM_IO_NOT_FOUND, PLATFORM_IO_UNEXPECTED_EOF,
    };

    /// Runs `body` over a bare store on the root fiber and a captured
    /// sink: the natives under test never reach the split.
    fn with_store<R>(body: impl FnOnce(&mut Heaps, &mut OutputSink) -> R) -> R {
        let mut objects = crate::object::Objects::new(crate::fiber::FIBER_ROOT);
        let mut fibers: Vec<crate::fiber::Fiber> = Vec::new();
        let mut claims = vec![crate::claims::ClaimTable::default()];
        let mut heaps = Heaps::new(
            crate::fiber::FIBER_ROOT,
            &mut objects,
            &mut fibers,
            &mut claims,
            true,
        );
        let mut out = OutputSink::captured();
        body(&mut heaps, &mut out)
    }

    /// The fixture's temp path: concurrent lane gates share the temp
    /// dir, so the stem takes the same pid suffix ds-cli's fixtures took.
    fn probe_path(stem: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("{stem}-{}.bin", std::process::id()))
    }

    /// The interned path word of the fixture `stem`.
    fn path_word(heaps: &mut Heaps, stem: &str) -> Value {
        let path = probe_path(stem);
        heaps.new_str(path.to_str().expect("a UTF-8 temp path").to_owned())
    }

    /// open answers a monotonic handle whose read answers the bytes, whose
    /// second read continues the position, and whose close turns later
    /// reads into the unknown-handle refusal.
    #[test]
    fn open_read_close_round_trip() {
        with_store(|heaps, out| {
            let path = probe_path("ds_vm_fsys_round_trip");
            std::fs::write(&path, b"probe-bytes!!").expect("the fixture writes");

            let word = path_word(heaps, "ds_vm_fsys_round_trip");
            let open = open_fn(heaps, out, &[word]).expect("the call traps nothing");
            let NativeResult::Tag {
                tag,
                payload: Value::I64(handle),
            } = open
            else {
                panic!("open answers a handle word: {open:?}");
            };
            assert_eq!(tag, PLATFORM_IO_OK);

            let read = read_raw_fn(heaps, out, &[Value::I64(handle), Value::I64(4)])
                .expect("the call traps nothing");
            let NativeResult::Tag {
                tag,
                payload: Value::Ref(bytes),
            } = read
            else {
                panic!("read_raw answers a bytes word: {read:?}");
            };
            assert_eq!(tag, PLATFORM_IO_OK);
            assert_eq!(
                heaps.bytes_at(bytes).expect("the bytes object reads"),
                b"prob"
            );

            close_raw_fn(heaps, out, &[Value::I64(handle)]).expect("close is total");
            let closed = read_raw_fn(heaps, out, &[Value::I64(handle), Value::I64(4)])
                .expect("the call traps nothing");
            let NativeResult::Tag { tag, .. } = closed else {
                panic!("read_raw answers a span: {closed:?}");
            };
            assert_eq!(tag, PLATFORM_IO_OTHER);
            let _ = std::fs::remove_file(&path);
        });
    }

    /// A short read answers the io_err span, never a partial payload, and
    /// the per-call cap is a refusal, not a clamp.
    #[test]
    fn short_reads_and_the_cap_refuse() {
        with_store(|heaps, out| {
            let path = probe_path("ds_vm_fsys_short");
            std::fs::write(&path, b"abc").expect("the fixture writes");
            let word = path_word(heaps, "ds_vm_fsys_short");
            let NativeResult::Tag {
                payload: Value::I64(handle),
                ..
            } = open_fn(heaps, out, &[word]).expect("open answers a handle")
            else {
                unreachable!("the open shape is pinned above");
            };
            let NativeResult::Tag { tag, .. } =
                read_raw_fn(heaps, out, &[Value::I64(handle), Value::I64(10)])
                    .expect("the call traps nothing")
            else {
                unreachable!("read_raw answers a span");
            };
            assert_eq!(tag, PLATFORM_IO_UNEXPECTED_EOF);
            let NativeResult::Tag { tag, .. } =
                read_raw_fn(heaps, out, &[Value::I64(handle), Value::I64(READ_CAP + 1)])
                    .expect("the call traps nothing")
            else {
                unreachable!("read_raw answers a span");
            };
            assert_eq!(tag, PLATFORM_IO_OTHER);
            let _ = std::fs::remove_file(&path);
        });
    }

    /// The path round: mkdir creates one level and answers
    /// already_exists over an existing entry, remove takes a file then
    /// the emptied directory (the entry itself deciding the pair) and
    /// answers not_found over a missing path.
    #[test]
    fn the_path_round_creates_and_removes() {
        with_store(|heaps, out| {
            let dir = probe_path("ds_vm_fsys_dirs").with_extension("");
            let _ = std::fs::remove_dir_all(&dir);
            let dir_word = heaps.new_str(dir.to_str().expect("a UTF-8 temp path").to_owned());

            let NativeResult::Tag { tag, .. } =
                mkdir_fn(heaps, out, &[dir_word]).expect("the call traps nothing")
            else {
                unreachable!("mkdir answers a span");
            };
            assert_eq!(tag, PLATFORM_IO_OK);
            let NativeResult::Tag { tag, .. } =
                mkdir_fn(heaps, out, &[dir_word]).expect("the call traps nothing")
            else {
                unreachable!("mkdir answers a span");
            };
            assert_eq!(tag, PLATFORM_IO_ALREADY_EXISTS);

            let file = dir.join("probe.bin");
            std::fs::write(&file, b"abcde").expect("the fixture writes");
            let file_word = heaps.new_str(file.to_str().expect("a UTF-8 temp path").to_owned());
            let NativeResult::Tag { tag, .. } =
                remove_fn(heaps, out, &[file_word]).expect("the call traps nothing")
            else {
                unreachable!("remove answers a span");
            };
            assert_eq!(tag, PLATFORM_IO_OK);
            let NativeResult::Tag { tag, .. } =
                remove_fn(heaps, out, &[dir_word]).expect("the call traps nothing")
            else {
                unreachable!("remove answers a span");
            };
            assert_eq!(tag, PLATFORM_IO_OK);
            let NativeResult::Tag { tag, .. } =
                remove_fn(heaps, out, &[dir_word]).expect("the call traps nothing")
            else {
                unreachable!("remove answers a span");
            };
            assert_eq!(tag, PLATFORM_IO_NOT_FOUND);
        });
    }

    /// The write face end to end: open_write truncates a stale probe
    /// (create-or-truncate), write_exact drains whole at the position,
    /// seek_raw answers the new absolute offset, flush answers unit, a
    /// negative offset and a closed handle refuse on the floors, and
    /// the idempotent close keeps a second close clean.
    #[test]
    fn the_write_face_writes_seeks_flushes_and_refuses() {
        with_store(|heaps, out| {
            let path = probe_path("ds_vm_fsys_write");
            std::fs::write(&path, b"stale-bytes").expect("the fixture writes");
            let word = heaps.new_str(path.to_str().expect("a UTF-8 temp path").to_owned());
            let NativeResult::Tag {
                tag,
                payload: Value::I64(handle),
            } = open_write_fn(heaps, out, &[word]).expect("the call traps nothing")
            else {
                panic!("open_write answers a handle word");
            };
            assert_eq!(tag, PLATFORM_IO_OK);
            let write = |heaps: &mut Heaps, out: &mut OutputSink, bytes: &[u8]| {
                let data = heaps.new_bytes(bytes.to_vec().into_boxed_slice());
                match write_raw_fn(heaps, out, &[Value::I64(handle), data]) {
                    Ok(NativeResult::Tag { tag, .. }) => assert_eq!(tag, PLATFORM_IO_OK),
                    other => panic!("the write answers a span: {other:?}"),
                }
            };
            write(heaps, out, b"line one\n");
            write(heaps, out, b"line two\n");
            let NativeResult::Tag {
                tag,
                payload: Value::I64(at),
            } = seek_raw_fn(heaps, out, &[Value::I64(handle), Value::I64(9)])
                .expect("the call traps nothing")
            else {
                panic!("seek answers a span");
            };
            assert_eq!(
                (tag, at),
                (PLATFORM_IO_OK, 9),
                "the offset answers absolute"
            );
            let NativeResult::Tag { tag, .. } =
                flush_raw_fn(heaps, out, &[Value::I64(handle)]).expect("the call traps nothing")
            else {
                panic!("flush answers a span");
            };
            assert_eq!(tag, PLATFORM_IO_OK);
            let NativeResult::Tag { tag, .. } =
                seek_raw_fn(heaps, out, &[Value::I64(handle), Value::I64(-1)])
                    .expect("the call traps nothing")
            else {
                panic!("seek answers a span");
            };
            assert_eq!(
                tag, PLATFORM_IO_OTHER,
                "a negative offset folds into the floor"
            );
            close_raw_fn(heaps, out, &[Value::I64(handle)]).expect("close is total");
            close_raw_fn(heaps, out, &[Value::I64(handle)]).expect("the second close is clean");
            let data = heaps.new_bytes(b"x".to_vec().into_boxed_slice());
            let NativeResult::Tag { tag, .. } =
                write_raw_fn(heaps, out, &[Value::I64(handle), data])
                    .expect("the call traps nothing")
            else {
                panic!("the write answers a span");
            };
            assert_eq!(tag, PLATFORM_IO_OTHER, "a closed handle names the floor");
            assert_eq!(
                std::fs::read(&path).expect("the file reads"),
                b"line one\nline two\n",
                "the writes landed at their positions"
            );
            let _ = std::fs::remove_file(&path);
        });
    }

    /// A non-empty directory refuses over the empty-only remove_dir:
    /// the platform's not-empty kind carries no io_err class, so it
    /// folds into the `io_other` floor.
    #[test]
    fn a_non_empty_directory_folds_into_the_other_floor() {
        with_store(|heaps, out| {
            let dir = probe_path("ds_vm_fsys_full").with_extension("");
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("inner")).expect("the fixture writes");
            let word = heaps.new_str(dir.to_str().expect("a UTF-8 temp path").to_owned());
            let NativeResult::Tag { tag, .. } =
                remove_fn(heaps, out, &[word]).expect("the call traps nothing")
            else {
                unreachable!("remove answers a span");
            };
            assert_eq!(tag, PLATFORM_IO_OTHER);
            let _ = std::fs::remove_dir_all(&dir);
        });
    }

    /// The path facts: `fs_sep` answers the host's one-char separator,
    /// `fs_is_dir` reads a directory true / a file / a missing path false
    /// over the ok side, and `fs_rename` moves the file and answers
    /// not_found over a missing source.
    #[test]
    fn the_path_facts_probe_move_and_answer_the_separator() {
        with_store(|heaps, out| {
            let NativeResult::Word(Value::Ref(sep)) =
                fs_sep_fn(heaps, out, &[]).expect("the call traps nothing")
            else {
                panic!("fs_sep answers a word");
            };
            let sep = heaps.str_at(sep).expect("the separator reads");
            assert_eq!(sep.len(), 1, "the separator is one char");
            assert!(sep == "/" || sep == "\\", "the separator is the host's own");

            let root = probe_path("ds_vm_fsys_facts");
            let dir = root.with_extension("d");
            let _ = std::fs::remove_dir_all(&dir);
            let _ = std::fs::remove_file(&root);
            std::fs::create_dir(&dir).expect("the fixture writes");
            std::fs::write(&root, b"move me").expect("the fixture writes");

            let dir_word = heaps.new_str(dir.to_str().expect("a UTF-8 temp path").to_owned());
            let file_word = heaps.new_str(root.to_str().expect("a UTF-8 temp path").to_owned());
            let missing_word = heaps.new_str(
                root.with_extension("absent")
                    .to_str()
                    .expect("a UTF-8 path")
                    .to_owned(),
            );
            for (word, want) in [
                (&dir_word, true),
                (&file_word, false),
                (&missing_word, false),
            ] {
                let NativeResult::Tag { tag, payload } =
                    fs_is_dir_fn(heaps, out, &[*word]).expect("the call traps nothing")
                else {
                    panic!("fs_is_dir answers a span");
                };
                assert_eq!(tag, PLATFORM_IO_OK);
                assert_eq!(payload, Value::Bool(want), "fs_is_dir reads {want}");
            }

            let moved = root.with_extension("moved");
            let moved_word = heaps.new_str(moved.to_str().expect("a UTF-8 temp path").to_owned());
            let NativeResult::Tag { tag, .. } =
                fs_rename_fn(heaps, out, &[file_word, moved_word]).expect("the call traps nothing")
            else {
                panic!("fs_rename answers a span");
            };
            assert_eq!(tag, PLATFORM_IO_OK);
            assert_eq!(
                std::fs::read(&moved).expect("the moved file reads"),
                b"move me"
            );
            assert!(!root.exists(), "the source left");

            let NativeResult::Tag { tag, .. } =
                fs_rename_fn(heaps, out, &[file_word, moved_word]).expect("the call traps nothing")
            else {
                panic!("fs_rename answers a span");
            };
            assert_eq!(
                tag, PLATFORM_IO_NOT_FOUND,
                "a missing source lands on its class"
            );

            let _ = std::fs::remove_dir_all(&dir);
            let _ = std::fs::remove_file(&moved);
        });
    }
}
