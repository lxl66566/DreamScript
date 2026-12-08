//! The platform tag classification, the io error-class mapping, and the
//! file and clock natives.

use std::{
    sync::LazyLock,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use super::*;

/// Whether a platform discriminant is one of the io failure classes.
#[must_use]
pub fn is_io_class(tag: u8) -> bool {
    matches!(
        tag,
        PLATFORM_IO_NOT_FOUND
            | PLATFORM_IO_PERMISSION_DENIED
            | PLATFORM_IO_ALREADY_EXISTS
            | PLATFORM_IO_TIMED_OUT
            | PLATFORM_IO_UNEXPECTED_EOF
            | PLATFORM_IO_OTHER
    )
}

/// Whether a platform discriminant is one of the net failure classes.
#[must_use]
pub fn is_net_class(tag: u8) -> bool {
    matches!(
        tag,
        PLATFORM_NET_TIMEOUT
            | PLATFORM_NET_REFUSED
            | PLATFORM_NET_ADDR_IN_USE
            | PLATFORM_NET_RESET
            | PLATFORM_NET_OTHER
    )
}

/// The io class of one OS failure: the `io_err` member the platform
/// discriminant answers by error class — every kind the classes name
/// lands on its tag, the rest folding into the `io_other` floor.
#[must_use]
pub(crate) fn io_class(err: &std::io::Error) -> u8 {
    use std::io::ErrorKind;
    match err.kind() {
        ErrorKind::NotFound => PLATFORM_IO_NOT_FOUND,
        ErrorKind::PermissionDenied => PLATFORM_IO_PERMISSION_DENIED,
        ErrorKind::AlreadyExists => PLATFORM_IO_ALREADY_EXISTS,
        ErrorKind::TimedOut | ErrorKind::WouldBlock => PLATFORM_IO_TIMED_OUT,
        ErrorKind::UnexpectedEof => PLATFORM_IO_UNEXPECTED_EOF,
        _ => PLATFORM_IO_OTHER,
    }
}

/// The `io_err` span: the failure's class discriminant with the word
/// the re-spanned member carries as the payload — the path classes
/// (not_found, permission_denied, already_exists) answer the path they
/// failed on, `io_other` the rendered message `"<op> <path>: <error>"`
/// (the OS message rides the floor alone), and the bare classes a
/// diagnostic detail the bare member discards at the classed re-span
/// and the total spelling prints.
pub(crate) fn io_err(
    heaps: &mut Heaps,
    op: &str,
    path: &str,
    err: &std::io::Error,
) -> NativeResult {
    let class = io_class(err);
    let detail = match class {
        PLATFORM_IO_NOT_FOUND | PLATFORM_IO_PERMISSION_DENIED | PLATFORM_IO_ALREADY_EXISTS => {
            path.to_owned()
        },
        _ => format!("{op} {path}: {err}"),
    };
    NativeResult::Tag {
        tag: class,
        payload: heaps.new_str(detail),
    }
}

pub(crate) fn read_file_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let path = heaps.str_at(ref_arg(args, 0)?)?.to_owned();
    Ok(match std::fs::read_to_string(&path) {
        Ok(text) => NativeResult::Tag {
            tag: PLATFORM_IO_OK,
            payload: heaps.new_str(text),
        },
        Err(err) => io_err(heaps, "read_file", &path, &err),
    })
}

pub(crate) fn write_file_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let path = heaps.str_at(ref_arg(args, 0)?)?.to_owned();
    // the contents stay a borrow of the store: the path is owned for the
    // error arm's message alone, and writing reads the bytes once
    let contents = heaps.str_at(ref_arg(args, 1)?)?;
    Ok(match std::fs::write(&path, contents.as_bytes()) {
        // create-or-truncate; the payload word is the inert unit word
        Ok(()) => NativeResult::Tag {
            tag: PLATFORM_IO_OK,
            payload: Value::I64(0),
        },
        Err(err) => io_err(heaps, "write_file", &path, &err),
    })
}

pub(crate) fn file_exists_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    // the checked spelling `bool | io_err`: a path the process can stat
    // answers its presence (an absent path the false side), and every
    // other stat failure its io_err class
    let path = heaps.str_at(ref_arg(args, 0)?)?.to_owned();
    Ok(match std::fs::metadata(&path) {
        Ok(_) => NativeResult::Tag {
            tag: PLATFORM_IO_OK,
            payload: Value::Bool(true),
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => NativeResult::Tag {
            tag: PLATFORM_IO_OK,
            payload: Value::Bool(false),
        },
        Err(err) => io_err(heaps, "file_exists", &path, &err),
    })
}

pub(crate) fn fs_list_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let dir = heaps.str_at(ref_arg(args, 0)?)?.to_owned();
    // sorted, so listing order never depends on the platform's readdir
    let names = match std::fs::read_dir(&dir) {
        Ok(entries) => entries
            .map(|entry| {
                let entry = entry?;
                match entry.file_name().into_string() {
                    Ok(name) => Ok(name),
                    // a name no string carries would list a path the caller
                    // could not address back, so it refuses the entry
                    Err(raw) => Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        format!("entry name is not UTF-8: {}", raw.display()),
                    )),
                }
            })
            .collect::<Result<Vec<String>, _>>(),
        Err(err) => Err(err),
    };
    let mut names = match names {
        Ok(names) => names,
        Err(err) => return Ok(io_err(heaps, "fs_list", &dir, &err)),
    };
    names.sort_unstable();
    let mut elems = Vec::with_capacity(names.len());
    for name in names {
        elems.push(heaps.new_str(name));
    }
    // each fresh name's birth count becomes the list's edge, so the
    // frame claim its alloc entered leaves with the adoption
    for elem in &elems {
        if let Value::Ref(word) = *elem {
            heaps.release_claim(word);
        }
    }
    Ok(NativeResult::Tag {
        tag: PLATFORM_IO_OK,
        payload: heaps.new_list(elems),
    })
}

/// `time() -> int`: the body behind the platform ABI's `time` op —
/// epoch nanoseconds, the duration since the Unix epoch clamped at
/// zero before it (the wall clock; durations measured over it bend
/// with the host's own clock adjustments).
#[allow(clippy::unnecessary_wraps)]
pub(crate) fn time_fn(
    _heaps: &mut Heaps,
    _out: &mut OutputSink,
    _args: &[Value],
) -> Result<NativeResult, Trap> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|span| span.as_nanos())
        .unwrap_or_default();
    Ok(NativeResult::Word(Value::I64(
        i64::try_from(nanos).unwrap_or(i64::MAX),
    )))
}

/// The monotonic clock's origin: fixed at the process's first `mono`
/// read, an arbitrary point whose only contract is that later reads
/// never go backward — differences between two reads measure elapsed
/// time, the absolute word carries no meaning.
pub(super) static MONO_ORIGIN: LazyLock<Instant> = LazyLock::new(Instant::now);

/// `mono() -> int`: the body behind the platform ABI's `mono` op — monotonic
/// nanoseconds since the process-fixed origin, never moving backward
/// and never bending with the host's wall-clock adjustments. The
/// natural pair for `sleep`: a span measured over `mono` words is the
/// span `sleep` waits.
#[allow(clippy::unnecessary_wraps)]
pub(crate) fn mono_fn(
    _heaps: &mut Heaps,
    _out: &mut OutputSink,
    _args: &[Value],
) -> Result<NativeResult, Trap> {
    let nanos = MONO_ORIGIN.elapsed().as_nanos();
    Ok(NativeResult::Word(Value::I64(
        i64::try_from(nanos).unwrap_or(i64::MAX),
    )))
}

/// `sleep(nanos: int) -> ()`: the body behind the platform ABI's
/// `sleep` op — park the calling fiber for at least the requested
/// nanoseconds (a negative span answers at once), the timer-only wait
/// shape: no IO interest, the deadline wheel's firing the completion
/// itself. The wheel owns the wait on every host alike — no reactor
/// needed, so one sleeping fiber never pins the single-thread executor
/// and a sibling's deadline still cuts it.
pub(crate) fn sleep_fn(
    _heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let nanos = i64_arg(args, 0)?;
    let span = Duration::from_nanos(nanos.max(0).cast_unsigned());
    let deadline = Instant::now() + span;
    Ok(NativeResult::Park(crate::sched::WorldWait::sleep(deadline)))
}

pub(crate) fn file_size_fn(
    heaps: &mut Heaps,
    _out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let path = heaps.str_at(ref_arg(args, 0)?)?.to_owned();
    Ok(match std::fs::metadata(&path) {
        // no filesystem carries a length past i64::MAX
        Ok(meta) => NativeResult::Tag {
            tag: PLATFORM_IO_OK,
            payload: Value::I64(i64::try_from(meta.len()).expect("file size fits i64")),
        },
        Err(err) => io_err(heaps, "file_size", &path, &err),
    })
}

/// The fs_list fixture's home: every test answers the unix-only
/// non-UTF-8 entry names, so the module rides the same gate.
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::{
        claims::ClaimTable,
        fiber::{FIBER_ROOT, Fiber},
        object::Objects,
    };

    /// The fixture's temp path: concurrent lane gates share the temp dir,
    /// so the stem takes the same pid suffix the fsys fixtures took.
    fn probe_dir(stem: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("{stem}-{}", std::process::id()))
    }

    /// `fs_list` over `dir`: the tag and, under the ok member, the listed
    /// names — a failure answers its message in the same vec (the payload
    /// words intern into the fixture's own store, so they read out here).
    fn list(dir: &std::path::Path) -> (u8, Vec<String>) {
        let mut objects = Objects::new(FIBER_ROOT);
        let mut fibers: Vec<Fiber> = Vec::new();
        let mut claims = vec![ClaimTable::default()];
        let mut heaps = Heaps::new(FIBER_ROOT, &mut objects, &mut fibers, &mut claims, true);
        let mut out = OutputSink::captured();
        let word = heaps.new_str(dir.to_str().expect("a UTF-8 fixture path").to_owned());
        let answer = fs_list_fn(&mut heaps, &mut out, &[word]).expect("the call traps nothing");
        let NativeResult::Tag { tag, payload } = answer else {
            panic!("fs_list answers a span: {answer:?}");
        };
        let Value::Ref(payload) = payload else {
            panic!("the payload is a string or list word: {payload:?}");
        };
        if tag != PLATFORM_IO_OK {
            let message = heaps.str_at(payload).expect("the message reads").to_owned();
            return (tag, vec![message]);
        }
        let elems = heaps
            .list_at(payload)
            .expect("the ok payload is a list")
            .0
            .to_vec();
        let names = elems
            .iter()
            .map(|elem| match *elem {
                Value::Ref(word) => heaps.str_at(word).expect("the element reads").to_owned(),
                other => panic!("a listed name is a string word: {other:?}"),
            })
            .collect();
        (tag, names)
    }

    /// An entry name no string carries refuses its listing instead of a
    /// lossy spelling the caller cannot address back; the decodable names
    /// beside it list as before once the entry is gone.
    #[test]
    fn an_unrepresentable_entry_name_refuses_the_listing() {
        use std::os::unix::ffi::OsStrExt;
        let dir = probe_dir("ds_vm_fs_list_utf8");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir(&dir).expect("the fixture dir");
        std::fs::write(dir.join("plain"), b"").expect("the fixture writes");
        let raw = std::ffi::OsStr::from_bytes(b"not-\xff-utf8");
        std::fs::write(dir.join(raw), b"").expect("the fixture writes");
        let (tag, answer) = list(&dir);
        assert_eq!(tag, PLATFORM_IO_OTHER, "the entry floors on io_other");
        assert!(
            answer[0].contains("entry name is not UTF-8"),
            "the refusal names the entry: {answer:?}"
        );
        std::fs::remove_file(dir.join(raw)).expect("the fixture clears");
        assert_eq!(
            list(&dir),
            (PLATFORM_IO_OK, vec!["plain".to_owned()]),
            "the decodable names still list"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
