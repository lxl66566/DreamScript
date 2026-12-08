//! The reactor behind the net/time faces: readiness over IO handles, installed through the
//! capability seam as VM state — an embedder that installs nothing keeps the
//! blocking natives, so blocking semantics stay a host choice and never
//! a language fact. The trait names the platform shapes (epoll on
//! Linux, kqueue on macOS, IOCP the named remainder; io_uring a later
//! swap behind the same trait), and the drivers are implementations
//! over the OS's own C symbols with no reactor crate between the
//! binding and the system — nothing unvetted enters the dependency
//! policy's queue (the loader-binding precedent). Timers are NOT the
//! reactor's: the scheduler owns a deadline wheel in user space and
//! hands `poll` the distance to the nearest deadline as its timeout,
//! so every port implements the same timer discipline over the one
//! readiness primitive.

use std::time::Duration;

/// One watched IO handle: an OS-level resource identity (a file
/// descriptor on Unix, a socket handle on Windows), opaque to the
/// scheduler. Portability over std's split raw-handle types: a driver
/// converts once at its edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IoHandle(pub u64);

/// The reserved token of the host's shutdown interest: a host registers its own shutdown door
/// — Linux's signalfd — as one more reactor interest under this token,
/// and the drive reads its wake as the shutdown event, never a wait.
/// Minted wait tokens count up from zero, so the reservation can never
/// collide.
pub const SHUTDOWN_TOKEN: u64 = u64::MAX;

/// One zero-timeout drain of the reserved shutdown token's wake: the
/// drive's quanta observation and the fork-pool batch pump share this
/// read. A refused poll reads as no wake. The drivers are
/// level-triggered, so a standing wake stays readable after the drain
/// and events under wait tokens are never consumed by it — whoever
/// polls next answers them again.
pub(crate) fn poll_shutdown_wake(driver: &mut dyn Reactor) -> bool {
    let mut events = Vec::new();
    if driver.poll(Some(Duration::ZERO), &mut events).is_err() {
        return false;
    }
    events.iter().any(|event| event.token == SHUTDOWN_TOKEN)
}

/// The readiness direction one interest watches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// The handle can be read without blocking.
    Read,
    /// The handle can be written without blocking.
    Write,
}

/// One readiness event the reactor answered: the registration's token
/// and the directions reported ready.
#[derive(Clone, Copy, Debug)]
pub struct TokenEvent {
    /// The token the interest registered under.
    pub token: u64,
    /// Readiness was reported for reading.
    pub read: bool,
    /// Readiness was reported for writing.
    pub write: bool,
    /// The handle's peer is gone (EPOLLHUP) or the handle errored
    /// (EPOLLERR): a read interest answers now — the pipe's orderly
    /// end or the error word — so a read-direction wake must take it.
    /// The kernel reports a pipe whose write end closed with an empty
    /// buffer as HUP alone, no IN bit.
    pub hup: bool,
}

/// A driver's refusal, rendered: the OS detail, never a panic — a
/// failed registration or poll surfaces to the program through its own
/// error channel (the net error span) instead of killing the drive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReactorError(pub String);

/// Readiness over IO handles: register an interest under a token,
/// drop it, and wait for events up to `timeout` (no timeout = block
/// until an event). Level-triggered semantics: a reported readiness
/// persists until consumed, so a spurious wake is answered by the
/// scheduler simply polling again — no event is ever lost to a missed
/// edge.
pub trait Reactor {
    /// Watches `handle` for `dir` readiness, reporting under `token`.
    /// One handle names one live interest: registering a handle an
    /// existing interest already watches under another token refuses
    /// (replacing the interest would strand the standing wait's
    /// wake), while a registration under the same token re-aims the
    /// existing interest (a direction change).
    fn register(
        &mut self,
        handle: IoHandle,
        dir: Direction,
        token: u64,
    ) -> Result<(), ReactorError>;

    /// Drops every interest watched on `handle`. Total: an unknown
    /// handle is a no-op, so a cancellation racing a close stays clean.
    fn deregister(&mut self, handle: IoHandle) -> Result<(), ReactorError>;

    /// Waits for readiness up to `timeout`, appending events to
    /// `events` (cleared first): the one blocking call the
    /// single-thread executor makes when no fiber is runnable.
    fn poll(
        &mut self,
        timeout: Option<Duration>,
        events: &mut Vec<TokenEvent>,
    ) -> Result<(), ReactorError>;
}

/// The platform's default driver, `None` where none is implemented:
/// the epoll driver on Linux and the kqueue driver on macOS (IOCP is
/// the named next driver; a host with no driver keeps the blocking
/// natives — installing no reactor is always a coherent choice, never
/// an error).
#[must_use]
pub fn platform_default() -> Option<Box<dyn Reactor>> {
    #[cfg(target_os = "linux")]
    {
        Epoll::new()
            .ok()
            .map(|epoll| Box::new(epoll) as Box<dyn Reactor>)
    }
    #[cfg(target_os = "macos")]
    {
        Kqueue::new()
            .ok()
            .map(|kqueue| Box::new(kqueue) as Box<dyn Reactor>)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

/// The kqueue ABI's pure half: the kevent record, the filter and flag
/// constants, and the decode the driver's answers ride — compiled with
/// the driver (macOS) and with its pins, so the mapping tables pin
/// against synthetic records on the Linux leg too and the macOS CI leg
/// runs the same pins beside the live driver.
#[cfg(any(target_os = "macos", test))]
mod kevent_map {
    use std::{ffi::c_void, time::Duration};

    use super::Direction;

    // the kernel ABI constants: the two filters the driver registers,
    // the change ops, and the answer flags — stable values, not headers
    pub const EVFILT_READ: i16 = -1;
    pub const EVFILT_WRITE: i16 = -2;
    pub const EV_ADD: u16 = 0x0001;
    pub const EV_DELETE: u16 = 0x0002;
    /// The receipt flag the driver's probe-delete rides, paired with
    /// EV_DELETE so the kernel answers each change row — the driver
    /// alone uses it; the pins keep the rest of the table honest.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub const EV_RECEIPT: u16 = 0x0040;
    pub const EV_ERROR: u16 = 0x4000;
    pub const EV_EOF: u16 = 0x8000;

    /// One kevent record, the changelist's row and the eventlist's
    /// answer alike. Darwin's natural layout — the padding absorbing
    /// the 2+2+4 flag run — needs none of the epoll driver's
    /// packed-record spelling: the token rides the udata pointer word
    /// whole, so no halves to assemble.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Kevent {
        pub ident: usize,
        pub filter: i16,
        pub flags: u16,
        pub fflags: u32,
        pub data: isize,
        pub udata: *mut c_void,
    }

    // the ABI contract this file stands on: darwin's 32-byte record,
    // padding included
    const _: () = assert!(size_of::<Kevent>() == 32);

    impl Kevent {
        /// The empty answer slot the wait batch hands the kernel;
        /// the driver alone fills the batch — the pins fill their own
        /// rows through `change`.
        #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
        pub const EMPTY: Self = Self {
            ident: 0,
            filter: 0,
            flags: 0,
            fflags: 0,
            data: 0,
            udata: std::ptr::null_mut(),
        };

        /// One change row: the fd's ident, the filter, the op flags,
        /// the token in the udata word the answer carries back.
        #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
        pub fn change(fd: i32, filter: i16, op: u16, token: u64) -> Self {
            Self {
                ident: fd as usize,
                filter,
                flags: op,
                fflags: 0,
                data: 0,
                udata: token as usize as *mut c_void,
            }
        }

        /// The answer's token, the udata word the registration stored.
        #[must_use]
        #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
        pub fn token(&self) -> u64 {
            self.udata as usize as u64
        }
    }

    /// The wait's deadline as the timespec the kevent call takes:
    /// `None` names the unbounded wait (a null pointer at the call),
    /// the zero timeout answers at once (the shutdown drain's own
    /// never-waiting read), any finite distance its exact nanoseconds —
    /// kqueue's own granularity, finer than the epoll driver's
    /// millisecond rounding.
    #[must_use]
    pub fn wait_timespec(timeout: Option<Duration>) -> Option<Timespec> {
        timeout.map(|wait| Timespec {
            sec: isize::try_from(wait.as_secs()).unwrap_or(isize::MAX),
            nsec: isize::try_from(wait.subsec_nanos()).unwrap_or(0),
        })
    }

    /// The timespec the kevent call takes.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Timespec {
        pub sec: isize,
        pub nsec: isize,
    }

    /// The knote filter one readiness direction registers.
    #[must_use]
    pub fn direction_filter(direction: Direction) -> i16 {
        match direction {
            Direction::Read => EVFILT_READ,
            Direction::Write => EVFILT_WRITE,
        }
    }

    /// One answered event's decode: the filter names the readiness
    /// direction, EV_EOF the peer's end — a read must still be
    /// attempted, the flag saying the end stands, the data word how
    /// much rides ahead of it — and EV_ERROR the change's own refusal,
    /// never minted by a changeless wait but decoded as the hangup the
    /// error class wants, the epoll driver's ERR arm the same.
    #[must_use]
    pub fn decode(filter: i16, flags: u16) -> (bool, bool, bool) {
        let read = filter == EVFILT_READ;
        let write = filter == EVFILT_WRITE;
        let hup = flags & (EV_EOF | EV_ERROR) != 0;
        (read, write, hup)
    }

    #[cfg(test)]
    mod tests {
        use std::time::Duration;

        use super::{
            Direction, EV_ADD, EV_DELETE, EV_EOF, EVFILT_READ, EVFILT_WRITE, Kevent, decode,
            direction_filter, wait_timespec,
        };

        /// The filters name the directions they serve, the constants
        /// the ABI fixes: a read interest rides EVFILT_READ, a write
        /// interest EVFILT_WRITE — the decode's whole direction table.
        #[test]
        fn the_filters_name_the_directions() {
            assert_eq!(direction_filter(Direction::Read), EVFILT_READ);
            assert_eq!(direction_filter(Direction::Write), EVFILT_WRITE);
            assert_eq!(EVFILT_READ, -1);
            assert_eq!(EVFILT_WRITE, -2);
        }

        /// A synthetic batch decodes exactly: each record's filter
        /// names its direction bit, its token survives the udata round
        /// trip whole — including the high-bit and reserved tokens —
        /// and a filter neither direction serves decodes neither bit.
        #[test]
        fn a_synthetic_batch_decodes_exact_directions_and_tokens() {
            for token in [0, 7, 0x7000_0002, u64::MAX] {
                let row = Kevent::change(9, EVFILT_READ, EV_ADD, token);
                assert_eq!(row.token(), token, "the udata word carries the token");
                let (read, write, hup) = decode(row.filter, row.flags);
                assert!(
                    read && !write && !hup,
                    "a read row decodes read: {read},{write},{hup}"
                );
            }
            let row = Kevent::change(9, EVFILT_WRITE, EV_ADD, 11);
            let (read, write, hup) = decode(row.filter, row.flags);
            assert!(!read && write && !hup, "a write row decodes write");
            let foreign = Kevent::change(9, 0, EV_DELETE, 0);
            let (read, write, hup) = decode(foreign.filter, foreign.flags);
            assert!(!read && !write && !hup, "a foreign filter decodes nothing");
        }

        /// EV_EOF stands beside the direction bits, never instead of
        /// them: the kernel reports a readable-but-ending socket with
        /// the read bit and the end flag together (the data word naming
        /// the bytes still ahead), and the decode surfaces both — the
        /// read wake must attempt the read, the hangup must be seen.
        #[test]
        fn the_hup_flag_stands_beside_the_direction_bits() {
            let (read, write, hup) = decode(EVFILT_READ, EV_EOF);
            assert!(read && hup && !write, "an ending read row carries both");
            let (_, _, hup) = decode(EVFILT_WRITE, EV_EOF);
            assert!(hup, "an ending write row carries the end");
            let (_, _, hup) = decode(EVFILT_READ, 0);
            assert!(!hup, "no end flag, no hangup");
        }

        /// The deadline's timespec: `None` blocks, the zero timeout
        /// answers at once, a finite distance keeps its sub-second
        /// nanoseconds, and an absurd distance saturates rather than
        /// wrapping.
        #[test]
        fn the_wait_timespec_names_the_deadline() {
            assert!(wait_timespec(None).is_none(), "no timeout, no timespec");
            let zero = wait_timespec(Some(Duration::ZERO)).expect("the zero timeout answers");
            assert_eq!(
                (zero.sec, zero.nsec),
                (0, 0),
                "the zero timeout is a zero timespec"
            );
            let split = wait_timespec(Some(Duration::from_millis(1500))).expect("the split");
            assert_eq!((split.sec, split.nsec), (1, 500_000_000), "the exact split");
            let huge = wait_timespec(Some(Duration::from_secs(u64::MAX))).expect("the saturation");
            assert!(huge.sec > 0, "an absurd distance saturates, never wraps");
        }
    }
}

/// The epoll driver (Linux): one epoll set, level-triggered interests
/// keyed by token in the event's user data word, over the OS's own
/// `epoll_create1`/`epoll_ctl`/`epoll_wait` symbols.
#[cfg(target_os = "linux")]
#[derive(Debug)]
pub struct Epoll {
    epfd: i32,
    /// The token each watched handle's interest stands under: epoll
    /// holds one row per fd, so a registration under another token
    /// would silently replace the standing row and strand its wait's
    /// wake — the map lets the register refuse that, the same token's
    /// re-aim keeping its replace. A watched fd closed without a
    /// deregister leaves its row stale, which the next registration's
    /// successful ADD clears (the kernel's row died with the fd).
    tokens: std::collections::HashMap<IoHandle, u64>,
}

#[cfg(target_os = "linux")]
mod epoll_imp {
    //! The OS binding: three symbols off the platform libc, the same
    //! shape the ffi loader's binding takes — no reactor crate, no raw
    //! asm, no new dependency.
    pub use std::ffi::c_int;

    // the kernel ABI constants: ops and event bits, stable since 2.6
    pub const EPOLL_CTL_ADD: c_int = 1;
    pub const EPOLL_CTL_DEL: c_int = 2;
    pub const EPOLL_CTL_MOD: c_int = 3;
    pub const EPOLLIN: u32 = 0x001;
    pub const EPOLLOUT: u32 = 0x004;
    pub const EPOLLERR: u32 = 0x008;
    pub const EPOLLHUP: u32 = 0x010;
    pub const EPOLL_CLOEXEC: c_int = 0x80000;

    /// The kernel's epoll_event is `__attribute__((packed))`: 12 bytes,
    /// the u64 data word at offset 4. A natural-alignment repr(C)
    /// `{u32, u64}` puts its data at offset 8 and strides 16 bytes, so
    /// the kernel's packed writes and the reader's aligned reads
    /// disagree about where the token lives: a single-event batch
    /// reads its token from bytes that happen to hold it, but every
    /// earlier event of a multi-event batch has the NEXT event's
    /// kernel-written bits land in its data word's high half — a token
    /// the wait table never minted, its wake silently dropped. The
    /// three-u32 spelling keeps the 12-byte stride with no packed
    /// field references: the data word assembles from its halves.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct EpollEvent {
        pub events: u32,
        pub data_lo: u32,
        pub data_hi: u32,
    }

    impl EpollEvent {
        // the halves are the layout itself: packing a u64 token into the
        // kernel's offset-4 word splits it at 32 bits by construction
        #[allow(clippy::cast_possible_truncation)]
        pub fn new(events: u32, data: u64) -> Self {
            Self {
                events,
                data_lo: data as u32,
                data_hi: (data >> 32) as u32,
            }
        }

        pub fn data(&self) -> u64 {
            u64::from(self.data_lo) | (u64::from(self.data_hi) << 32)
        }
    }

    // the ABI contract this file stands on: one packed event, 12 bytes
    const _: () = assert!(size_of::<EpollEvent>() == 12);

    unsafe extern "C" {
        pub fn epoll_create1(flags: c_int) -> c_int;
        pub fn epoll_ctl(epfd: c_int, op: c_int, fd: c_int, event: *mut EpollEvent) -> c_int;
        pub fn epoll_wait(
            epfd: c_int,
            events: *mut EpollEvent,
            maxevents: c_int,
            timeout: c_int,
        ) -> c_int;
    }
}

#[cfg(target_os = "linux")]
impl Epoll {
    /// One fresh epoll set. Fails only if the kernel refuses the
    /// descriptor (the fd ceiling).
    pub fn new() -> Result<Self, ReactorError> {
        // SAFETY: the epoll ABI's plain call; the returned fd is the
        // set's own handle, closed on drop.
        let epfd = unsafe { epoll_imp::epoll_create1(epoll_imp::EPOLL_CLOEXEC) };
        if epfd < 0 {
            return Err(ReactorError(format!(
                "epoll_create1: {}",
                std::io::Error::last_os_error()
            )));
        }
        Ok(Self {
            epfd,
            tokens: std::collections::HashMap::new(),
        })
    }

    /// The ctl helper over one interest change.
    fn ctl(
        &self,
        op: epoll_imp::c_int,
        handle: IoHandle,
        events: u32,
        token: u64,
    ) -> Result<(), ReactorError> {
        let fd = i32::try_from(handle.0)
            .map_err(|_| ReactorError(format!("handle {} is no fd", handle.0)))?;
        let mut event = epoll_imp::EpollEvent::new(events, token);
        // SAFETY: the plain ctl call; `event` outlives the call.
        if unsafe { epoll_imp::epoll_ctl(self.epfd, op, fd, &raw mut event) } < 0 {
            return Err(ReactorError(format!(
                "epoll_ctl: {}",
                std::io::Error::last_os_error()
            )));
        }
        Ok(())
    }

    #[cfg(test)]
    /// Seeds the token map with the row a closed fd leaves behind: the
    /// kernel's interest died with the fd, so a registration under that
    /// handle ADDs cleanly while the map still names the old wait. The
    /// stale-row pin seeds it directly instead of racing the process's fd
    /// allocator for the freed number.
    pub(crate) fn seed_stale_row(&mut self, handle: IoHandle, token: u64) {
        self.tokens.insert(handle, token);
    }
}

#[cfg(target_os = "linux")]
impl Reactor for Epoll {
    fn register(
        &mut self,
        handle: IoHandle,
        dir: Direction,
        token: u64,
    ) -> Result<(), ReactorError> {
        let bits = match dir {
            Direction::Read => epoll_imp::EPOLLIN,
            Direction::Write => epoll_imp::EPOLLOUT,
        };
        // a fresh fd ADDs its own row; a watched fd's ADD answers
        // EEXIST, and the standing row's token decides: the same
        // token re-aims (the re-arm's direction flip), another token
        // refuses — replacing the row would strand the standing
        // wait's wake
        if self
            .ctl(epoll_imp::EPOLL_CTL_ADD, handle, bits, token)
            .is_err()
        {
            if self.tokens.get(&handle).is_some_and(|&live| live != token) {
                return Err(ReactorError(format!(
                    "handle {} is registered under another wait",
                    handle.0
                )));
            }
            self.ctl(epoll_imp::EPOLL_CTL_MOD, handle, bits, token)?;
        }
        self.tokens.insert(handle, token);
        Ok(())
    }

    fn deregister(&mut self, handle: IoHandle) -> Result<(), ReactorError> {
        // DEL with a null event: an unknown fd answers ENOENT, the
        // total no-op the cancellation races want
        let fd = i32::try_from(handle.0)
            .map_err(|_| ReactorError(format!("handle {} is no fd", handle.0)))?;
        // SAFETY: the plain ctl call with no event payload.
        if unsafe {
            epoll_imp::epoll_ctl(
                self.epfd,
                epoll_imp::EPOLL_CTL_DEL,
                fd,
                std::ptr::null_mut(),
            )
        } < 0
        {
            let err = std::io::Error::last_os_error();
            if !matches!(
                err.raw_os_error(),
                Some(2 | 9) // ENOENT: never registered; EBADF: already closed
            ) {
                return Err(ReactorError(format!("epoll_ctl: {err}")));
            }
        }
        self.tokens.remove(&handle);
        Ok(())
    }

    fn poll(
        &mut self,
        timeout: Option<Duration>,
        events: &mut Vec<TokenEvent>,
    ) -> Result<(), ReactorError> {
        events.clear();
        let mut raw = [epoll_imp::EpollEvent::new(0, 0); 64];
        let millis = match timeout {
            // the zero timeout is the shutdown drain's own
            // never-waiting read: a standing wake answers at once,
            // nothing parks. Any other finite distance pays epoll's own
            // rounding of a sub-millisecond remainder up to 1ms, the
            // finer wait available through this symbol
            Some(wait) if wait.is_zero() => 0,
            Some(wait) => i32::try_from(wait.as_millis().min(i32::MAX as u128 - 1) + 1)
                .unwrap_or(i32::MAX - 1),
            None => -1,
        };
        // SAFETY: the plain wait call; `raw` holds the answers.
        // maxevents names the 64-slot batch's own length, a fixed small
        // bound the wait cannot exceed
        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
        let n = unsafe {
            epoll_imp::epoll_wait(
                self.epfd,
                raw.as_mut_ptr(),
                raw.len() as epoll_imp::c_int,
                millis,
            )
        };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            // EINTR: no event arrived, the caller polls again — an
            // empty answer, never a refusal
            if err.raw_os_error() == Some(4) {
                return Ok(());
            }
            return Err(ReactorError(format!("epoll_wait: {err}")));
        }
        // a negative count was refused above, so the widening keeps
        // every remaining answer
        #[allow(clippy::cast_sign_loss)]
        for event in &raw[..n as usize] {
            events.push(TokenEvent {
                token: event.data(),
                read: event.events & epoll_imp::EPOLLIN != 0,
                write: event.events & epoll_imp::EPOLLOUT != 0,
                hup: event.events & (epoll_imp::EPOLLHUP | epoll_imp::EPOLLERR) != 0,
            });
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
impl Drop for Epoll {
    fn drop(&mut self) {
        // SAFETY: the set's own fd, adopted by the owned handle that
        // closes it on drop — exactly once, never twice.
        {
            use std::os::fd::FromRawFd;
            drop(unsafe { std::os::fd::OwnedFd::from_raw_fd(self.epfd) });
        }
    }
}

/// The kqueue driver (macOS): one kqueue set, level-triggered knotes
/// keyed by the token in the event's udata word, over the OS's own
/// `kqueue`/`kevent` symbols. The epoll driver's twin at the same
/// size and contract: no EV_CLEAR, so a standing readiness answers
/// again until the wait consumes it (the spurious wake is answered by
/// polling again, no event ever lost to a missed edge); the token map
/// refusing a cross-token steal; the stale row a deregister-less close
/// leaves behind clearing at the next registration.
#[cfg(target_os = "macos")]
#[derive(Debug)]
pub struct Kqueue {
    kq: i32,
    /// Each watched handle's live interest: the token it stands under
    /// and the direction its knote watches. kqueue holds one knote per
    /// (ident, filter) pair — unlike epoll's single row per fd, a
    /// re-aim whose ADD ran alone would leave both knotes live — so
    /// the map names the direction a re-aim or steal-probe must drop,
    /// and a watched fd closed without a deregister leaves the row
    /// stale exactly as the epoll map's (the knote died with the fd).
    interests: std::collections::HashMap<IoHandle, Interest>,
}

#[cfg(target_os = "macos")]
#[derive(Clone, Copy, Debug)]
struct Interest {
    token: u64,
    dir: Direction,
}

#[cfg(target_os = "macos")]
mod kqueue_imp {
    //! The OS binding: two symbols off the platform libc, the epoll
    //! driver's own shape — no reactor crate, no new dependency.
    pub use std::ffi::c_int;

    use super::kevent_map::{Kevent, Timespec};

    unsafe extern "C" {
        pub fn kqueue() -> c_int;
        pub fn kevent(
            kq: c_int,
            changelist: *const Kevent,
            nchanges: c_int,
            eventlist: *mut Kevent,
            nevents: c_int,
            timeout: *const Timespec,
        ) -> c_int;
    }
}

#[cfg(target_os = "macos")]
impl Kqueue {
    const EBADF: i32 = 9;
    const EINTR: i32 = 4;
    /// The errnos a delete or add answers for a row that no longer
    /// stands: ENOENT (never registered, or the ident's knote died
    /// with the fd) and EBADF (the fd itself closed). The same values
    /// both ABIs spell, the epoll driver's DEL tolerance the same;
    /// EINTR is the wait's empty answer.
    const ENOENT: i32 = 2;

    /// One fresh kqueue set. Fails only if the kernel refuses the
    /// descriptor (the fd ceiling).
    pub fn new() -> Result<Self, ReactorError> {
        // SAFETY: the kqueue ABI's plain call; the returned fd is the
        // set's own handle, closed on drop. The kernel hands the
        // descriptor back exec-closed by its own default, the epoll
        // driver's explicit CLOEXEC flag the same guarantee.
        let kq = unsafe { kqueue_imp::kqueue() };
        if kq < 0 {
            return Err(ReactorError(format!(
                "kqueue: {}",
                std::io::Error::last_os_error()
            )));
        }
        Ok(Self {
            kq,
            interests: std::collections::HashMap::new(),
        })
    }

    /// One change row over `handle`, answered by errno (the register's
    /// stale-row probe reads it): a refused change answers the errno,
    /// an accepted one zero.
    fn ctl_errno(&self, filter: i16, op: u16, handle: IoHandle, token: u64) -> Result<(), i32> {
        let fd = i32::try_from(handle.0).map_err(|_| Self::EBADF)?;
        let change = kevent_map::Kevent::change(fd, filter, op, token);
        // SAFETY: the plain change call; the changelist is the one
        // row, no eventlist — the kernel answers the change at once.
        let rc = unsafe {
            kqueue_imp::kevent(
                self.kq,
                &change,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null(),
            )
        };
        if rc < 0 {
            return Err(std::io::Error::last_os_error()
                .raw_os_error()
                .unwrap_or(Self::EBADF));
        }
        Ok(())
    }

    /// The ctl helper, the refusal rendered.
    fn ctl(&self, filter: i16, op: u16, handle: IoHandle, token: u64) -> Result<(), ReactorError> {
        self.ctl_errno(filter, op, handle, token)
            .map_err(|errno| ReactorError(format!("kevent(op {op:#06x}): errno {errno}")))
    }

    #[cfg(test)]
    /// Seeds the interest map with the row a closed fd leaves behind:
    /// the kernel's knote died with the fd, so a registration under
    /// that handle ADDs cleanly while the map still names the old
    /// wait. The stale-row pin seeds it directly instead of racing the
    /// process's fd allocator for the freed number.
    pub(crate) fn seed_stale_row(&mut self, handle: IoHandle, token: u64) {
        self.interests.insert(handle, Interest {
            token,
            dir: Direction::Read,
        });
    }
}

#[cfg(target_os = "macos")]
impl Reactor for Kqueue {
    fn register(
        &mut self,
        handle: IoHandle,
        dir: Direction,
        token: u64,
    ) -> Result<(), ReactorError> {
        let filter = kevent_map::direction_filter(dir);
        match self.interests.get(&handle) {
            // the same token re-aims its own interest (the re-arm's
            // direction flip): the old filter's knote drops first —
            // kqueue holds one knote per (ident, filter), so the ADD
            // alone would leave both live — and the fresh ADD carries
            // the re-aim
            Some(&live) if live.token == token => {
                if live.dir != dir {
                    self.ctl(
                        kevent_map::direction_filter(live.dir),
                        kevent_map::EV_DELETE,
                        handle,
                        token,
                    )?;
                }
                self.ctl(filter, kevent_map::EV_ADD, handle, token)?;
            },
            // another token's claim: refuse the steal, naming the
            // standing wait — but distinguish the live row (its knote
            // answers the delete probe, restored at once under its own
            // token) from the stale one (the fd closed without a
            // deregister, its knote died with the fd), which clears and
            // ADDs cleanly. The restore is lossless under the
            // level-triggered contract: the re-added knote re-derives
            // its readiness from the socket.
            Some(&live) => {
                let live_filter = kevent_map::direction_filter(live.dir);
                match self.ctl_errno(live_filter, kevent_map::EV_DELETE, handle, live.token) {
                    Ok(()) => {
                        self.ctl(live_filter, kevent_map::EV_ADD, handle, live.token)?;
                        return Err(ReactorError(format!(
                            "handle {} is registered under another wait",
                            handle.0
                        )));
                    },
                    Err(Self::ENOENT | Self::EBADF) => {},
                    Err(errno) => {
                        return Err(ReactorError(format!("kevent(EV_DELETE): errno {errno}")));
                    },
                }
                self.ctl(filter, kevent_map::EV_ADD, handle, token)?;
            },
            None => self.ctl(filter, kevent_map::EV_ADD, handle, token)?,
        }
        self.interests.insert(handle, Interest { token, dir });
        Ok(())
    }

    fn deregister(&mut self, handle: IoHandle) -> Result<(), ReactorError> {
        // the delete is total: both filters answer, each tolerating the
        // row that never stood (ENOENT) or the fd already closed
        // (EBADF) — the unknown handle's no-op the cancellation races
        // want
        for filter in [kevent_map::EVFILT_READ, kevent_map::EVFILT_WRITE] {
            match self.ctl_errno(filter, kevent_map::EV_DELETE, handle, 0) {
                Err(Self::ENOENT | Self::EBADF) => {},
                Err(errno) => {
                    return Err(ReactorError(format!("kevent(EV_DELETE): errno {errno}")));
                },
                Ok(()) => {},
            }
        }
        self.interests.remove(&handle);
        Ok(())
    }

    fn poll(
        &mut self,
        timeout: Option<Duration>,
        events: &mut Vec<TokenEvent>,
    ) -> Result<(), ReactorError> {
        events.clear();
        let mut raw = [kevent_map::Kevent::EMPTY; 64];
        let wait = kevent_map::wait_timespec(timeout);
        // SAFETY: the plain wait call; `raw` holds the answers, the
        // deadline pointer null when the wait is unbounded. maxevents
        // names the 64-slot batch's own length, a fixed small bound the
        // wait cannot exceed.
        #[allow(clippy::cast_possible_truncation)]
        let n = unsafe {
            kqueue_imp::kevent(
                self.kq,
                std::ptr::null(),
                0,
                raw.as_mut_ptr(),
                raw.len() as kqueue_imp::c_int,
                wait.as_ref()
                    .map_or(std::ptr::null(), |ts| std::ptr::from_ref(ts)),
            )
        };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            // EINTR: no event arrived, the caller polls again — an
            // empty answer, never a refusal
            if err.raw_os_error() == Some(Self::EINTR) {
                return Ok(());
            }
            return Err(ReactorError(format!("kevent: {err}")));
        }
        // a negative count was refused above, so the widening keeps
        // every remaining answer
        #[allow(clippy::cast_sign_loss)]
        for event in &raw[..n as usize] {
            // only the two registered filters answer: any other filter
            // (none can stand — the driver registers READ and WRITE
            // alone) skips rather than fabricating a wake
            if event.filter != kevent_map::EVFILT_READ && event.filter != kevent_map::EVFILT_WRITE {
                continue;
            }
            let (read, write, hup) = kevent_map::decode(event.filter, event.flags);
            events.push(TokenEvent {
                token: event.token(),
                read,
                write,
                hup,
            });
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
impl Drop for Kqueue {
    fn drop(&mut self) {
        // SAFETY: the set's own fd, adopted by the owned handle that
        // closes it on drop — exactly once, never twice.
        {
            use std::os::fd::FromRawFd;
            drop(unsafe { std::os::fd::OwnedFd::from_raw_fd(self.kq) });
        }
    }
}

#[cfg(test)]
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod socket_fixtures {
    use std::{
        net::{TcpListener, TcpStream},
        os::fd::AsRawFd,
    };

    use super::IoHandle;

    /// A connected socket pair over a loopback listener: the local
    /// test's transport.
    pub fn pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback listener");
        let addr = listener.local_addr().expect("local address");
        let dialer = TcpStream::connect(addr).expect("dialer connects");
        let (acceptor, _) = listener.accept().expect("acceptor accepted");
        (dialer, acceptor)
    }

    pub fn handle(stream: &TcpStream) -> IoHandle {
        IoHandle(u64::try_from(stream.as_raw_fd()).expect("fd fits u64"))
    }
}

#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests {
    use std::{
        io::{Read, Write},
        os::fd::AsRawFd,
        time::Duration,
    };

    use super::{
        socket_fixtures::{handle, pair},
        *,
    };

    /// A pipe whose writer closed with its buffer drained reports the
    /// hangup: the kernel spells that pipe's end HUP alone — no IN bit
    /// — so the decode must surface it as `hup`, a read wake answering
    /// the pipe's orderly end over it (the parked proc read's lost
    /// wake over a child's exit).
    #[test]
    fn a_drained_pipe_reports_its_hangup() {
        let mut child = std::process::Command::new("sh")
            .arg("-c")
            .arg("exit 0")
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("the child spawns");
        let mut out = child.stdout.take().expect("the pipe's read end");
        child.wait().expect("the child exits");
        let pipe = IoHandle(u64::try_from(out.as_raw_fd()).expect("fd fits u64"));
        let mut reactor = Epoll::new().expect("epoll set");
        reactor
            .register(pipe, Direction::Read, 13)
            .expect("register");
        let mut events = Vec::new();
        reactor
            .poll(Some(Duration::from_millis(200)), &mut events)
            .expect("poll");
        assert_eq!(events.len(), 1, "the closed pipe reports");
        assert_eq!(events[0].token, 13);
        assert!(events[0].hup, "the drained pipe's end spells HUP");
        let mut buf = [0; 8];
        assert_eq!(out.read(&mut buf).expect("the hup pipe reads"), 0);
        drop(reactor);
        drop(out);
    }

    /// Readiness follows the data: a registered reader sits quiet
    /// until the peer writes, then reports, then goes quiet again once
    /// consumed.
    #[test]
    fn readiness_follows_the_data() {
        let (mut dialer, mut acceptor) = pair();
        acceptor.set_nonblocking(true).expect("nonblocking");
        let mut reactor = Epoll::new().expect("epoll set");
        reactor
            .register(handle(&acceptor), Direction::Read, 7)
            .expect("register");
        let mut events = Vec::new();
        // quiet: a zero timeout polls without blocking and answers
        // nothing
        reactor
            .poll(Some(Duration::from_millis(0)), &mut events)
            .expect("poll");
        assert!(events.is_empty(), "no data yet, no event");
        dialer.write_all(b"x").expect("peer writes");
        dialer.flush().expect("flush");
        // level-triggered: the event persists across polls until read
        for _ in 0..2 {
            reactor
                .poll(Some(Duration::from_millis(50)), &mut events)
                .expect("poll");
            assert_eq!(events.len(), 1, "the readable event stands");
            assert_eq!(events[0].token, 7);
            assert!(events[0].read);
        }
        let mut buf = [0; 8];
        assert_eq!(acceptor.read(&mut buf).expect("read"), 1);
        reactor
            .poll(Some(Duration::from_millis(0)), &mut events)
            .expect("poll");
        assert!(events.is_empty(), "consumed, quiet again");
        reactor.deregister(handle(&acceptor)).expect("deregister");
    }

    /// Write readiness: a fresh socket's send buffer has room, so a
    /// write interest reports immediately; deregistration is total.
    #[test]
    fn write_readiness_and_total_deregistration() {
        let (dialer, acceptor) = pair();
        dialer.set_nonblocking(true).expect("nonblocking");
        let mut reactor = Epoll::new().expect("epoll set");
        reactor
            .register(handle(&dialer), Direction::Write, 9)
            .expect("register");
        let mut events = Vec::new();
        reactor
            .poll(Some(Duration::from_millis(0)), &mut events)
            .expect("poll");
        assert_eq!(events.len(), 1, "the buffer has room");
        assert!(events[0].write);
        reactor.deregister(handle(&dialer)).expect("deregister");
        // an unknown handle's deregistration is the no-op
        reactor.deregister(handle(&dialer)).expect("total");
        reactor
            .poll(Some(Duration::from_millis(0)), &mut events)
            .expect("poll");
        assert!(events.is_empty(), "no interest stands");
        drop(acceptor);
    }

    /// A multi-event batch reports every token exactly: the kernel's
    /// packed epoll_event writes 12 bytes per event, so an aligned
    /// reader's earlier tokens once absorbed the next event's bits as
    /// their high half — a token the wait table never minted, its wake
    /// silently dropped. Two simultaneously-readable fds pin the contract.
    #[test]
    fn a_multi_event_batch_reports_every_token_exactly() {
        let (mut dialer_a, acceptor_a) = pair();
        let (mut dialer_b, acceptor_b) = pair();
        acceptor_a.set_nonblocking(true).expect("nonblocking");
        acceptor_b.set_nonblocking(true).expect("nonblocking");
        let mut reactor = Epoll::new().expect("epoll set");
        reactor
            .register(handle(&acceptor_a), Direction::Read, 11)
            .expect("register a");
        reactor
            .register(handle(&acceptor_b), Direction::Read, 0x7000_0002)
            .expect("register b");
        dialer_a.write_all(b"a").expect("a writes");
        dialer_b.write_all(b"b").expect("b writes");
        let _ = dialer_a.flush();
        let _ = dialer_b.flush();
        let mut events = Vec::new();
        reactor
            .poll(Some(Duration::from_millis(500)), &mut events)
            .expect("poll");
        assert_eq!(events.len(), 2, "both fds report in the one batch");
        let tokens: Vec<u64> = events.iter().map(|event| event.token).collect();
        // the high-bit token makes any bit-spill pollution loud: the
        // old layout folded the other event's EPOLLIN into token 11
        assert!(
            tokens.contains(&11) && tokens.contains(&0x7000_0002),
            "exact tokens, got {tokens:?}"
        );
        for event in &events {
            assert!(event.read);
        }
    }

    /// The blocking wait: a poll with no timeout answers the event the
    /// peer's write delivers from another thread.
    #[test]
    fn a_blocking_poll_answers_the_peer() {
        let (mut dialer, acceptor) = pair();
        acceptor.set_nonblocking(true).expect("nonblocking");
        let mut reactor = Epoll::new().expect("epoll set");
        reactor
            .register(handle(&acceptor), Direction::Read, 3)
            .expect("register");
        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            dialer.write_all(b"late").expect("peer writes late");
            dialer
        });
        let mut events = Vec::new();
        reactor.poll(None, &mut events).expect("poll");
        assert_eq!(events.len(), 1, "the late write woke the wait");
        assert_eq!(events[0].token, 3);
        writer.join().expect("writer lands").flush().ok();
    }

    /// One handle names one live interest: a second token's
    /// registration over a watched fd refuses loud — the silent
    /// replacement would strand the first wait's wake (the parked
    /// fiber waiting a connection that never wakes it) — while the
    /// first token's own re-registration re-aims the row (the
    /// direction flip the re-arm rides) and the standing wake survives
    /// both.
    #[test]
    fn a_second_tokens_registration_refuses_over_a_watched_fd() {
        let (dialer, acceptor) = pair();
        acceptor.set_nonblocking(true).expect("nonblocking");
        dialer.set_nonblocking(true).expect("nonblocking");
        let mut reactor = Epoll::new().expect("epoll set");
        reactor
            .register(handle(&acceptor), Direction::Read, 7)
            .expect("register");
        // another token's interest on the same fd refuses, naming the
        // standing row (never a silent replace)
        let refused = reactor
            .register(handle(&acceptor), Direction::Write, 8)
            .expect_err("another token's registration refuses");
        assert!(
            refused.0.starts_with("handle ")
                && refused.0.ends_with(" is registered under another wait"),
            "the refusal names the steal: {}",
            refused.0
        );
        // the same token re-aims its own row (the direction flip)
        reactor
            .register(handle(&acceptor), Direction::Write, 7)
            .expect("the re-aim replaces its own interest");
        // the standing wake survived: the re-aimed interest reports
        // under the first token alone
        let mut events = Vec::new();
        reactor
            .poll(Some(Duration::from_millis(50)), &mut events)
            .expect("poll");
        assert_eq!(events.len(), 1, "the re-aimed row reports: {events:?}");
        assert_eq!(events[0].token, 7, "the standing token holds the fd");
        assert!(events[0].write, "the re-aimed interest watches writes");
        // the deregister drops the row, so a fresh token registers
        reactor.deregister(handle(&acceptor)).expect("deregister");
        reactor
            .register(handle(&acceptor), Direction::Read, 9)
            .expect("a fresh token registers over the dropped row");
    }

    /// A watched fd closed without a deregister leaves the token map stale;
    /// a registration under that number ADDs cleanly (the kernel's row died
    /// with the fd) — a stale row never answers a false refusal. The row is
    /// seeded directly: chasing the process's fd allocator for the freed
    /// number failed eight runs in ten beside the crate's socket tests.
    #[test]
    fn a_stale_map_row_never_refuses_a_fresh_registration() {
        let (_dialer, acceptor) = pair();
        let fresh = handle(&acceptor);
        let mut reactor = Epoll::new().expect("epoll set");
        // the row a deregister-less close strands, with no kernel row left
        reactor.seed_stale_row(fresh, 5);
        reactor
            .register(fresh, Direction::Read, 9)
            .expect("the stale row carries no standing interest");
        assert_eq!(
            reactor.tokens.get(&fresh),
            Some(&9),
            "the stale token is replaced"
        );
        // a live row under another token keeps its refusal
        assert!(
            reactor.register(fresh, Direction::Read, 7).is_err(),
            "a live row under another token still refuses the steal"
        );
    }

    /// The platform default exists on Linux (the tier-1 host) and is
    /// the epoll driver.
    #[test]
    fn the_platform_default_is_epoll_on_linux() {
        let mut reactor = platform_default().expect("linux has a driver");
        // a registration round trip proves the box is live
        let (dialer, acceptor) = pair();
        acceptor.set_nonblocking(true).expect("nonblocking");
        reactor
            .register(handle(&acceptor), Direction::Read, 1)
            .expect("register through the box");
        drop(dialer);
        drop(acceptor);
    }
}

#[cfg(test)]
#[cfg(target_os = "macos")]
mod kqueue_tests {
    use std::{
        io::{Read, Write},
        os::fd::AsRawFd,
        time::Duration,
    };

    use super::{
        socket_fixtures::{handle, pair},
        *,
    };

    /// A pipe whose writer closed with its buffer drained reports the
    /// hangup: kqueue spells that pipe's end EV_EOF on the read filter
    /// — the decode's hup, a read wake answering the pipe's orderly
    /// end over it (the parked proc read's lost wake over a child's
    /// exit; the EVFILT_PROC arm a later slice).
    #[test]
    fn a_drained_pipe_reports_its_hangup() {
        let mut child = std::process::Command::new("sh")
            .arg("-c")
            .arg("exit 0")
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("the child spawns");
        let mut out = child.stdout.take().expect("the pipe's read end");
        child.wait().expect("the child exits");
        let pipe = IoHandle(u64::try_from(out.as_raw_fd()).expect("fd fits u64"));
        let mut reactor = Kqueue::new().expect("kqueue set");
        reactor
            .register(pipe, Direction::Read, 13)
            .expect("register");
        let mut events = Vec::new();
        reactor
            .poll(Some(Duration::from_millis(200)), &mut events)
            .expect("poll");
        assert_eq!(events.len(), 1, "the closed pipe reports");
        assert_eq!(events[0].token, 13);
        assert!(events[0].hup, "the drained pipe's end spells EV_EOF");
        assert!(events[0].read, "the end rides the read filter");
        let mut buf = [0; 8];
        assert_eq!(out.read(&mut buf).expect("the hup pipe reads"), 0);
        drop(reactor);
        drop(out);
    }

    /// Readiness follows the data: a registered reader sits quiet
    /// until the peer writes, then reports, then goes quiet again once
    /// consumed — the level-triggered contract (no EV_CLEAR) the
    /// trait's expectations stand on.
    #[test]
    fn readiness_follows_the_data() {
        let (mut dialer, mut acceptor) = pair();
        acceptor.set_nonblocking(true).expect("nonblocking");
        let mut reactor = Kqueue::new().expect("kqueue set");
        reactor
            .register(handle(&acceptor), Direction::Read, 7)
            .expect("register");
        let mut events = Vec::new();
        // quiet: a zero timeout polls without blocking and answers
        // nothing
        reactor
            .poll(Some(Duration::from_millis(0)), &mut events)
            .expect("poll");
        assert!(events.is_empty(), "no data yet, no event");
        dialer.write_all(b"x").expect("peer writes");
        dialer.flush().expect("flush");
        // level-triggered: the event persists across polls until read
        for _ in 0..2 {
            reactor
                .poll(Some(Duration::from_millis(50)), &mut events)
                .expect("poll");
            assert_eq!(events.len(), 1, "the readable event stands");
            assert_eq!(events[0].token, 7);
            assert!(events[0].read);
        }
        let mut buf = [0; 8];
        assert_eq!(acceptor.read(&mut buf).expect("read"), 1);
        reactor
            .poll(Some(Duration::from_millis(0)), &mut events)
            .expect("poll");
        assert!(events.is_empty(), "consumed, quiet again");
        reactor.deregister(handle(&acceptor)).expect("deregister");
    }

    /// Write readiness: a fresh socket's send buffer has room, so a
    /// write interest reports immediately; deregistration drops both
    /// filters' knotes (kqueue holds one per (ident, filter)), the
    /// unknown handle's second deregistration the total no-op.
    #[test]
    fn write_readiness_and_total_deregistration() {
        let (dialer, acceptor) = pair();
        dialer.set_nonblocking(true).expect("nonblocking");
        let mut reactor = Kqueue::new().expect("kqueue set");
        reactor
            .register(handle(&dialer), Direction::Write, 9)
            .expect("register");
        let mut events = Vec::new();
        reactor
            .poll(Some(Duration::from_millis(0)), &mut events)
            .expect("poll");
        assert_eq!(events.len(), 1, "the buffer has room");
        assert!(events[0].write);
        reactor.deregister(handle(&dialer)).expect("deregister");
        // an unknown handle's deregistration is the no-op
        reactor.deregister(handle(&dialer)).expect("total");
        reactor
            .poll(Some(Duration::from_millis(0)), &mut events)
            .expect("poll");
        assert!(events.is_empty(), "no interest stands");
        drop(acceptor);
    }

    /// A multi-event batch reports every token exactly: the udata word
    /// carries the token whole (no packed halves to assemble), and two
    /// simultaneously-readable fds pin the round trip through the
    /// kernel — the high-bit token makes any pollution loud.
    #[test]
    fn a_multi_event_batch_reports_every_token_exactly() {
        let (mut dialer_a, acceptor_a) = pair();
        let (mut dialer_b, acceptor_b) = pair();
        acceptor_a.set_nonblocking(true).expect("nonblocking");
        acceptor_b.set_nonblocking(true).expect("nonblocking");
        let mut reactor = Kqueue::new().expect("kqueue set");
        reactor
            .register(handle(&acceptor_a), Direction::Read, 11)
            .expect("register a");
        reactor
            .register(handle(&acceptor_b), Direction::Read, 0x7000_0002)
            .expect("register b");
        dialer_a.write_all(b"a").expect("a writes");
        dialer_b.write_all(b"b").expect("b writes");
        let _ = dialer_a.flush();
        let _ = dialer_b.flush();
        let mut events = Vec::new();
        reactor
            .poll(Some(Duration::from_millis(500)), &mut events)
            .expect("poll");
        assert_eq!(events.len(), 2, "both fds report in the one batch");
        let tokens: Vec<u64> = events.iter().map(|event| event.token).collect();
        assert!(
            tokens.contains(&11) && tokens.contains(&0x7000_0002),
            "exact tokens, got {tokens:?}"
        );
        for event in &events {
            assert!(event.read);
        }
    }

    /// The blocking wait: a poll with no timeout answers the event the
    /// peer's write delivers from another thread.
    #[test]
    fn a_blocking_poll_answers_the_peer() {
        let (mut dialer, acceptor) = pair();
        acceptor.set_nonblocking(true).expect("nonblocking");
        let mut reactor = Kqueue::new().expect("kqueue set");
        reactor
            .register(handle(&acceptor), Direction::Read, 3)
            .expect("register");
        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            dialer.write_all(b"late").expect("peer writes late");
            dialer
        });
        let mut events = Vec::new();
        reactor.poll(None, &mut events).expect("poll");
        assert_eq!(events.len(), 1, "the late write woke the wait");
        assert_eq!(events[0].token, 3);
        writer.join().expect("writer lands").flush().ok();
    }

    /// One handle names one live interest: a second token's
    /// registration over a watched fd refuses loud — the steal probe
    /// restores the standing knote it read, so the first wait's wake
    /// survives — while the first token's own re-registration re-aims
    /// the row (the direction flip: kqueue keeps one knote per
    /// (ident, filter), so the old filter's knote must drop) and the
    /// standing wake survives both.
    #[test]
    fn a_second_tokens_registration_refuses_over_a_watched_fd() {
        let (mut dialer, mut acceptor) = pair();
        acceptor.set_nonblocking(true).expect("nonblocking");
        dialer.set_nonblocking(true).expect("nonblocking");
        let mut reactor = Kqueue::new().expect("kqueue set");
        reactor
            .register(handle(&acceptor), Direction::Read, 7)
            .expect("register");
        // another token's interest on the same fd refuses, naming the
        // standing row (never a silent replace)
        let refused = reactor
            .register(handle(&acceptor), Direction::Write, 8)
            .expect_err("another token's registration refuses");
        assert!(
            refused.0.starts_with("handle ")
                && refused.0.ends_with(" is registered under another wait"),
            "the refusal names the steal: {}",
            refused.0
        );
        // the refused steal left the standing interest standing: the
        // read knote still reports under the first token
        let mut events = Vec::new();
        dialer.write_all(b"x").expect("the peer writes");
        let _ = dialer.flush();
        reactor
            .poll(Some(Duration::from_millis(200)), &mut events)
            .expect("poll");
        assert_eq!(events.len(), 1, "the restored row reports: {events:?}");
        assert_eq!(events[0].token, 7, "the standing token holds the fd");
        assert!(events[0].read, "the read interest survived the refusal");
        // the same token re-aims its own row (the direction flip)
        reactor
            .register(handle(&acceptor), Direction::Write, 7)
            .expect("the re-aim replaces its own interest");
        // the read is consumed so the read filter goes quiet, and the
        // re-aimed write interest reports alone
        let mut buf = [0; 8];
        assert_eq!(acceptor.read(&mut buf).expect("read"), 1);
        reactor
            .poll(Some(Duration::from_millis(50)), &mut events)
            .expect("poll");
        assert_eq!(events.len(), 1, "the re-aimed row reports: {events:?}");
        assert_eq!(events[0].token, 7, "the standing token holds the fd");
        assert!(events[0].write, "the re-aimed interest watches writes");
        // the deregister drops the row, so a fresh token registers
        reactor.deregister(handle(&acceptor)).expect("deregister");
        reactor
            .register(handle(&acceptor), Direction::Read, 9)
            .expect("a fresh token registers over the dropped row");
    }

    /// A watched fd closed without a deregister leaves the interest map
    /// stale; a registration under that number ADDs cleanly (the
    /// kernel's knote died with the fd) — a stale row never answers a
    /// false refusal. The row is seeded directly: chasing the process's
    /// fd allocator for the freed number failed eight runs in ten beside
    /// the crate's socket tests.
    #[test]
    fn a_stale_map_row_never_refuses_a_fresh_registration() {
        let (_dialer, acceptor) = pair();
        let fresh = handle(&acceptor);
        let mut reactor = Kqueue::new().expect("kqueue set");
        // the row a deregister-less close strands, with no kernel row left
        reactor.seed_stale_row(fresh, 5);
        reactor
            .register(fresh, Direction::Read, 9)
            .expect("the stale row carries no standing interest");
        assert_eq!(
            reactor.interests.get(&fresh).map(|live| live.token),
            Some(9),
            "the stale token is replaced"
        );
        // a live row under another token keeps its refusal
        assert!(
            reactor.register(fresh, Direction::Read, 7).is_err(),
            "a live row under another token still refuses the steal"
        );
    }

    /// The platform default exists on macOS (the dev-machine host) and
    /// is the kqueue driver.
    #[test]
    fn the_platform_default_is_kqueue_on_macos() {
        let mut reactor = platform_default().expect("macos has a driver");
        // a registration round trip proves the box is live
        let (dialer, acceptor) = pair();
        acceptor.set_nonblocking(true).expect("nonblocking");
        reactor
            .register(handle(&acceptor), Direction::Read, 1)
            .expect("register through the box");
        drop(dialer);
        drop(acceptor);
    }
}
