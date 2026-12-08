#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::net::TcpStream;

/// The raw OS socket binding of the parked connect: libc's own symbols — `socket`,
/// `fcntl(O_NONBLOCK)`, `connect`, and the completion probe — over no socket library, the reactor
/// driver's OS-own-symbols precedent. The parked connect belongs to the unix drivers (Linux's
/// epoll, macOS's kqueue alike); any other host keeps the blocking twin under whatever reactor it
/// installs.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) mod raw_sock {
    use std::{
        ffi::c_int,
        io,
        net::SocketAddr,
        os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd},
    };

    // the kernel ABI constants: address families, the stream socket
    // kind, the fcntl commands and the non-blocking flag, the
    // in-progress errnos — stable per-ABI values, not headers, and the
    // two ABIs diverge where named. The v6 family number and the errno
    // spellings are each platform's own; the non-blocking flag is
    // Linux's octal against Darwin's bit; the exec-closed flag rides
    // the type word only where the kernel accepts it (Linux), Darwin's
    // socket() taking no type flags so its flag lands on the fd
    // itself (F_SETFD below).
    pub const AF_INET: c_int = 2;
    #[cfg(target_os = "linux")]
    pub const AF_INET6: c_int = 10;
    #[cfg(target_os = "macos")]
    pub const AF_INET6: c_int = 30;
    pub const SOCK_STREAM: c_int = 1;
    #[cfg(target_os = "linux")]
    pub const SOCK_CLOEXEC: c_int = 0o2_000_000;
    #[cfg(target_os = "macos")]
    pub const F_SETFD: c_int = 2;
    #[cfg(target_os = "macos")]
    pub const FD_CLOEXEC: c_int = 1;
    pub const F_SETFL: c_int = 4;
    #[cfg(target_os = "linux")]
    pub const O_NONBLOCK: c_int = 0o4000;
    #[cfg(target_os = "macos")]
    pub const O_NONBLOCK: c_int = 0x4;
    #[cfg(target_os = "linux")]
    pub const EINPROGRESS: c_int = 115;
    #[cfg(target_os = "macos")]
    pub const EINPROGRESS: c_int = 36;
    #[cfg(target_os = "linux")]
    pub const EISCONN: c_int = 106;
    #[cfg(target_os = "macos")]
    pub const EISCONN: c_int = 39;
    #[cfg(target_os = "linux")]
    pub const EALREADY: c_int = 114;
    #[cfg(target_os = "macos")]
    pub const EALREADY: c_int = 37;

    /// The v4 sockaddr, one record per ABI: Linux's family word is two
    /// bytes with no length; Darwin's record carries the one-byte
    /// length first (`sin_len`, the size its socket calls expect) and
    /// the family in the second byte. Both spell sixteen bytes.
    #[cfg(target_os = "linux")]
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct SockAddrIn {
        pub family: u16,
        pub port: u16,
        pub addr: [u8; 4],
        pub zero: [u8; 8],
    }

    #[cfg(target_os = "macos")]
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct SockAddrIn {
        pub len: u8,
        pub family: u8,
        pub port: u16,
        pub addr: [u8; 4],
        pub zero: [u8; 8],
    }

    /// The v6 sockaddr, the same per-ABI split as the v4 record (the
    /// `sin6_len` byte ahead of the family on Darwin), both spellings
    /// twenty-eight bytes.
    #[cfg(target_os = "linux")]
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct SockAddrIn6 {
        pub family: u16,
        pub port: u16,
        pub flowinfo: u32,
        pub addr: [u8; 16],
        pub scope_id: u32,
    }

    #[cfg(target_os = "macos")]
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct SockAddrIn6 {
        pub len: u8,
        pub family: u8,
        pub port: u16,
        pub flowinfo: u32,
        pub addr: [u8; 16],
        pub scope_id: u32,
    }

    /// The sockaddr the two families address; only written, then passed
    /// by pointer to the one call that reads it.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub union SockAddr {
        pub v4: SockAddrIn,
        pub v6: SockAddrIn6,
    }

    unsafe extern "C" {
        fn socket(domain: c_int, kind: c_int, protocol: c_int) -> c_int;
        fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
        #[link_name = "connect"]
        fn sys_connect(fd: c_int, addr: *const SockAddr, len: u32) -> c_int;
    }

    impl SockAddrIn {
        /// One v4 record over the network-order port and the address
        /// octets, the family and (Darwin) the length byte filled.
        #[cfg(target_os = "linux")]
        fn fill(port: u16, octets: [u8; 4]) -> Self {
            Self {
                family: u16::try_from(AF_INET).expect("the v4 family fits u16"),
                port,
                addr: octets,
                zero: [0; 8],
            }
        }

        #[cfg(target_os = "macos")]
        fn fill(port: u16, octets: [u8; 4]) -> Self {
            Self {
                len: 16,
                family: u8::try_from(AF_INET).expect("the v4 family fits u8"),
                port,
                addr: octets,
                zero: [0; 8],
            }
        }
    }

    impl SockAddrIn6 {
        /// One v6 record: the flowinfo field stays zero (no traffic
        /// class carried), the scope id the address's own.
        #[cfg(target_os = "linux")]
        fn fill(port: u16, octets: [u8; 16], scope_id: u32) -> Self {
            Self {
                family: u16::try_from(AF_INET6).expect("the v6 family fits u16"),
                port,
                flowinfo: 0,
                addr: octets,
                scope_id,
            }
        }

        #[cfg(target_os = "macos")]
        fn fill(port: u16, octets: [u8; 16], scope_id: u32) -> Self {
            Self {
                len: 28,
                family: u8::try_from(AF_INET6).expect("the v6 family fits u8"),
                port,
                flowinfo: 0,
                addr: octets,
                scope_id,
            }
        }
    }

    /// One address's sockaddr and its length, filled per family.
    fn fill(addr: &SocketAddr) -> (SockAddr, u32) {
        match addr {
            SocketAddr::V4(a) => (
                SockAddr {
                    v4: SockAddrIn::fill(a.port().to_be(), a.ip().octets()),
                },
                16,
            ),
            SocketAddr::V6(a) => (
                SockAddr {
                    v6: SockAddrIn6::fill(a.port().to_be(), a.ip().octets(), a.scope_id()),
                },
                28,
            ),
        }
    }

    /// Opens one exec-closed, non-blocking TCP socket of `family`.
    pub fn open_stream(family: c_int) -> io::Result<OwnedFd> {
        // SAFETY: the plain socket call; a negative answer is the OS
        // refusal, a nonnegative one the fd the owned handle adopts.
        // Linux spells the exec-closed flag in the type word; Darwin's
        // socket() takes no type flags, so its flag rides the fcntl
        // below.
        #[cfg(target_os = "linux")]
        let fd = unsafe { socket(family, SOCK_STREAM | SOCK_CLOEXEC, 0) };
        #[cfg(target_os = "macos")]
        let fd = unsafe { socket(family, SOCK_STREAM, 0) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the fd is owned from here; the flag calls only flip
        // its disposition
        let owned = unsafe { OwnedFd::from_raw_fd(fd) };
        #[cfg(target_os = "macos")]
        {
            // the exec-closed flag Linux's type word carried: the fd's
            // own flag here, set before the descriptor can leak anywhere
            // SAFETY: the plain fcntl flag call
            if unsafe { fcntl(fd, F_SETFD, FD_CLOEXEC) } < 0 {
                return Err(io::Error::last_os_error());
            }
        }
        // SAFETY: the plain fcntl flag call
        if unsafe { fcntl(fd, F_SETFL, O_NONBLOCK) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(owned)
    }

    /// What one failed `connect` call's errno says about the attempt: `Connected`
    /// when the socket stands connected (`EISCONN`), `Pending` while the attempt
    /// is still in flight (`EINPROGRESS`/`EALREADY`), or the attempt's own
    /// failure for every other errno.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ConnectState {
        /// The socket stands connected: the call found the attempt landed.
        Connected,
        /// The attempt is still in flight.
        Pending,
        /// The attempt's own failure.
        Failed,
    }

    /// The state one failed `connect` call's errno names. A host signal that cut
    /// the syscall (`EINTR`) stays on the pending side beside
    /// `EINPROGRESS`/`EALREADY`: the call moved nothing and the attempt runs on,
    /// so refusal would abandon a connection the kernel still completes.
    #[must_use]
    pub fn connect_state(err: &io::Error) -> ConnectState {
        if err.kind() == io::ErrorKind::Interrupted {
            return ConnectState::Pending;
        }
        match err.raw_os_error() {
            Some(EISCONN) => ConnectState::Connected,
            Some(EINPROGRESS | EALREADY) => ConnectState::Pending,
            _ => ConnectState::Failed,
        }
    }

    /// One connect call, the test lever in front: an armed synthesized interrupt
    /// answers in place of the syscall.
    fn connect_call(fd: &OwnedFd, sockaddr: &SockAddr, len: u32) -> io::Result<c_int> {
        crate::net::os_call(|| {
            // SAFETY: the plain connect call over the stack address; the union
            // was just written with the family the address names
            Ok(unsafe { sys_connect(fd.as_raw_fd(), sockaddr, len) })
        })
    }

    /// One failed connect call's attempt answer: `Ok(true)` stands in progress
    /// (the wake probes its completion), `Ok(false)` the socket stands
    /// connected, `Err` the attempt's immediate refusal. The socket's ownership
    /// stays with the caller on every arm, so a pending attempt keeps its fd.
    fn connect_failed(err: io::Error) -> io::Result<bool> {
        match connect_state(&err) {
            ConnectState::Connected => Ok(false),
            ConnectState::Pending => Ok(true),
            ConnectState::Failed => Err(err),
        }
    }

    /// Starts one non-blocking connect: `Ok(true)` the attempt stands
    /// in progress (the wake probes its completion), `Ok(false)` it
    /// connected at once, `Err` the immediate refusal.
    pub fn start_connect(fd: &OwnedFd, addr: &SocketAddr) -> io::Result<bool> {
        let (sockaddr, len) = fill(addr);
        let rc = match connect_call(fd, &sockaddr, len) {
            Ok(rc) => rc,
            // the test lever's synthesized host signal, classified like the
            // syscall's own errno
            Err(err) => return connect_failed(err),
        };
        if rc == 0 {
            return Ok(false);
        }
        connect_failed(io::Error::last_os_error())
    }

    /// The pending connect's completion probe: a second connect reads
    /// the attempt's own state — 0 or EISCONN connected, EALREADY still pending,
    /// EINTR still pending (a signal is no completion), any other errno the
    /// failure the attempt met.
    /// The textbook probe is getsockopt(SO_ERROR), but a host mediating
    /// socket calls through a security broker can leave the errno
    /// queue polluted (EPERM reported on a connected socket), and the
    /// second connect asks the socket's own state, not the queue.
    pub fn connect_done(fd: &OwnedFd, addr: &SocketAddr) -> io::Result<bool> {
        let (sockaddr, len) = fill(addr);
        let rc = match connect_call(fd, &sockaddr, len) {
            Ok(rc) => rc,
            // the test lever's synthesized host signal, classified like the
            // syscall's own errno
            Err(err) => return connect_failed(err),
        };
        if rc == 0 {
            return Ok(false);
        }
        connect_failed(io::Error::last_os_error())
    }

    #[cfg(test)]
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    mod tests {
        use std::net::SocketAddr;

        use super::{AF_INET, AF_INET6, SockAddr, SockAddrIn, SockAddrIn6, fill};

        /// The sockaddr records hold their ABI sizes on both spellings:
        /// sixteen for the v4 record, twenty-eight for the v6 one, the
        /// union the wider of the two — the length word the socket
        /// calls read matching the bytes the record writes.
        #[test]
        fn the_sockaddr_layouts_hold_their_abi_sizes() {
            assert_eq!(size_of::<SockAddrIn>(), 16);
            assert_eq!(size_of::<SockAddrIn6>(), 28);
            assert_eq!(size_of::<SockAddr>(), 28);
        }

        /// The fill names the family and the length: the v4 record
        /// carries AF_INET and its sixteen-byte length (Darwin's len
        /// byte ahead of the family byte), the v6 record AF_INET6 and
        /// twenty-eight bytes, the network-order port the address's own.
        #[test]
        fn the_fill_names_the_family_and_the_length() {
            let v4: SocketAddr = "127.0.0.1:8080".parse().expect("the v4 address");
            let (v4addr, v4len) = fill(&v4);
            assert_eq!(v4len, 16);
            #[cfg(target_os = "linux")]
            unsafe {
                assert_eq!(v4addr.v4.family, u16::try_from(AF_INET).expect("fits"));
            }
            #[cfg(target_os = "macos")]
            unsafe {
                assert_eq!(v4addr.v4.len, 16, "the v4 record names its own length");
                assert_eq!(v4addr.v4.family, u8::try_from(AF_INET).expect("fits"));
            }
            unsafe {
                assert_eq!(v4addr.v4.port, 8080u16.to_be(), "the port is network order");
                assert_eq!(v4addr.v4.addr, [127, 0, 0, 1]);
            }

            let v6: SocketAddr = "[fe80::1%1]:9090".parse().expect("the v6 address");
            let (v6addr, v6len) = fill(&v6);
            assert_eq!(v6len, 28);
            #[cfg(target_os = "linux")]
            unsafe {
                assert_eq!(v6addr.v6.family, u16::try_from(AF_INET6).expect("fits"));
            }
            #[cfg(target_os = "macos")]
            unsafe {
                assert_eq!(v6addr.v6.len, 28, "the v6 record names its own length");
                assert_eq!(v6addr.v6.family, u8::try_from(AF_INET6).expect("fits"));
            }
            unsafe {
                assert_eq!(v6addr.v6.port, 9090u16.to_be(), "the port is network order");
                assert_eq!(
                    v6addr.v6.addr,
                    "fe80::1"
                        .parse::<std::net::Ipv6Addr>()
                        .expect("the v6 ip")
                        .octets(),
                );
                assert_eq!(v6addr.v6.scope_id, 1, "the scoped address keeps its scope");
            }
        }
    }
}

/// Adopts one raw fd into the std stream it names (the parked
/// connect's completion): the fd's non-blocking disposition lives on
/// the open file description, so the stream keeps it.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) fn fd_into_stream(fd: std::os::fd::OwnedFd) -> TcpStream {
    use std::os::fd::{FromRawFd as _, IntoRawFd as _};
    // SAFETY: the fd is owned and closed exactly once — adopted by the
    // stream that takes it over
    unsafe { TcpStream::from_raw_fd(fd.into_raw_fd()) }
}

/// The OS-level registration key of one stream not yet owned by a
/// table (the accept-tls machine's accepted stream) — the raw_handle
/// twins' own rendering. The unix drivers' machines are the only
/// callers.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn stream_handle(stream: &TcpStream) -> Option<crate::reactor::IoHandle> {
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        u64::try_from(stream.as_raw_fd())
            .ok()
            .map(crate::reactor::IoHandle)
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawSocket;
        u64::try_from(stream.as_raw_socket())
            .ok()
            .map(crate::reactor::IoHandle)
    }
    #[cfg(not(any(unix, windows)))]
    {
        None
    }
}
