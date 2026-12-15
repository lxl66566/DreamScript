//! The TCP net natives: the network half of the platform surface.
//!
//! The net ops of the platform ABI's fixed table (the table contract in
//! `platform`'s module docs): `net_connect`, `net_send`,
//! `net_recv`, `net_close`, `http_get`, and the listener face
//! `net_listen`/`net_accept`/`net_listener_close`. The fallible ops
//! answer with the uniform two-word tag+payload span
//! — the shared success marker on word 0, the payload on word 1 — and
//! failures carry the class discriminant of the ambient `net_err` case
//! they answer by error class: a bounded wait that
//! expired answers `timeout`, every other failure `refused`, the
//! message `Ref` as payload shaped `"op target: detail"` like the file
//! natives' `io_err` messages. `net_close` and `net_listener_close`
//! alone answer the inert unit word (the idempotent close seams the
//! handle deinits pair with, `close_raw`'s contract).
//!
//! # Connection handles and lifetime
//!
//! A connection is VM state, not a heap object: the native calling
//! convention hands a body exactly two host references (the object store,
//! the output sink), so the connection table rides the sink the VM owns
//! ([`crate::native::OutputSink`], the store is per-fiber state) — the
//! same lifetime rule as the heap, and the sink's drop closes every
//! socket still open when the VM goes away.
//! `net_connect` answers an `i64` handle; handles are monotonic and never
//! reused, so a closed (or never-opened) id names no connection and every
//! later native on it answers `net_err` "unknown connection". `net_close`
//! removes the table entry and closes the socket; a connection left open
//! stays open until the VM drops. The close is total and idempotent: an
//! unknown handle is a no-op, not an error. The stdlib's `net_handle`
//! deinit pairs with that contract — the value's scope exit fires the
//! deinit on the id word even after the owner closed the connection
//! explicitly, and a second close must not turn a clean scope exit into a
//! halt.
//!
//! # Blocking discipline
//!
//! The natives block (the VM is single-fiber at this tier), but every
//! blocking wait is bounded: `net_connect` connects with a timeout, and
//! each socket's reads and writes carry read/write timeouts, all the same
//! configured duration ([`NET_TIMEOUT`], 3s by default, [`Vm::set_net_timeout`]).
//! A hostile host cannot hang the interpreter: a socket that never
//! answers yields `net_err` "timed out after ...".
//!
//! # Parking discipline
//!
//! Installing a reactor on the VM ([`crate::Vm::install_reactor`]) flips
//! the registered-connection surface to non-blocking and the data
//! natives to parking: `net_recv`/`net_send` attempt the op once
//! non-blocking and, when it would block, answer a park request the
//! dispatcher registers with the scheduler — the fiber parks, the drive
//! runs the next ready fiber, and the reactor's readiness (or the same
//! configured timeout, restated as the wait's deadline) completes the op
//! and delivers its answer at the parked site. `net_accept` parks the
//! same way on the listener's own readability (a pending connection is
//! readable), the wake performing the accept and registering the
//! accepted stream like a connecting one — but its park carries no
//! deadline: the signal is the quiet
//! accept's backstop, so the host's registered shutdown interest (or
//! the blocking twin's stop flag below) ends a quiet wait, every other
//! op's deadline discipline unchanged. Blocking stays the
//! embedder's platform choice: no reactor installed, the natives below
//! block exactly as before. `net_connect` and the plain `http_get`
//! exchange park too: std cannot open a
//! non-connecting socket, so the parked connect rides the raw OS
//! socket — libc's own `socket`/`fcntl(O_NONBLOCK)`/`connect` and
//! completion probe over no socket library, the epoll driver's
//! OS-own-symbols precedent — the writability interest parked on, the
//! wake probing completion and registering the stream like any other
//! handle. The plain fetch rides the same staged machine (connect,
//! request drain, response reads to the close), a step per wake, and
//! the https exchange rides the tls tier's parked twin — the rustls
//! session itself driven a step per readiness wake over the same
//! staged connect (its wants-write/wants-read naming the interest each
//! step watches); a non-Linux host keeps the blocking twins under any
//! reactor until its driver round owns the raw seam. The staged
//! connect's first step is the hostname resolution: under the reactor an IP-literal host connects
//! inline exactly the blocking twin's own resolution, a name resolves on the
//! connection table's resolver helper thread — std's own
//! `to_socket_addrs`, its completion posting the eventfd the reactor
//! watches ([`crate::resolver`]) — and the wake starts the connect
//! stage over the resolved addresses, a failed lookup answering its
//! own `net_err`; the resolution's parked wait keeps the configured
//! net-timeout bound like every other, and a reactor-less embedder or
//! non-Linux host keeps the inline blocking resolution.
//!
//! # Caps
//!
//! One `net_recv` reads at most `max_bytes` bytes, clamped to the 1 MiB
//! [`NET_CAP`] per call (a larger request streams across calls), and
//! `http_get` reads at most 1 MiB of decoded response body, answering
//! `net_err` past the cap — the chunked framing overhead free of the
//! count, the raw read bound ([`HTTP_RAW_BOUND`]) over the received
//! bytes the memory guard. The string recv validates UTF-8, an invalid payload the
//! taxonomy's own `utf8_err` tag (never a net class, never mangled
//! text); the binary twins `net_send_raw`/`net_recv_raw` move the
//! bytes as they stand, so a binary protocol is expressible.
//!
//! # The TLS tier
//!
//! `http_get` speaks HTTP/1.0 over a plain `std::net::TcpStream` — no
//! async runtime. The tls capability is a
//! host-level selection: where the platform provides it, the `http_get`
//! slot carries the routing body of [`crate::tls`] (an `https://` URL
//! rides rustls) and the capability's own `https_get` op is served;
//! where the host omits it, the plain body below stays and an `https://`
//! URL answers `net_err` naming the unprovided capability. The answer is
//! the response record the status line and the header section parse into
//! — the status the payload (a non-2xx answer is data, never a
//! failure), header names lowercased with a repeated name keeping its
//! last value, the body close-delimited (a `Content-Length` truncating
//! to its count), the `chunked` transfer coding decoded with its
//! framing free of the cap — and a transport failure (no terminator, a
//! status line that names no `HTTP/1.x` answer, a body past the cap or
//! invalid UTF-8) is the `net_err` the class mapping names. An interim
//! `1xx` answer precedes the final one and carries no body, so the
//! parse restarts past it; the `chunked` coding decodes natively (the
//! size lines' extensions and the trailers dropping, the terminating
//! zero chunk closing the body, a declared `Content-Length` standing
//! down to the framing), and any other coding refuses rather than
//! reaching the caller as its framing.
//!
//! The server half rides the same capability: the
//! host or test pins the rustls server identity
//! ([`crate::Vm::set_tls_server_config`], no default), and
//! `net_accept_tls` upgrades the accepted connection over it — the
//! staged handshake parking a step per wake under the reactor (the
//! unix drivers' own, the blocking twin anywhere else), the
//! completion registering the stream with its session so the
//! connection's `net_send`/`net_recv` ride the tls records.

use std::{
    io::{self, ErrorKind, Read, Write},
    net::{TcpListener, TcpStream, ToSocketAddrs},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use crate::{
    native::{
        NativeResult, OutputSink, PLATFORM_IO_OK, PLATFORM_NET_ADDR_IN_USE, PLATFORM_NET_OTHER,
        PLATFORM_NET_REFUSED, PLATFORM_NET_RESET, PLATFORM_NET_TIMEOUT, PLATFORM_UTF8_ERR, i64_arg,
        ref_arg,
    },
    object::Heaps,
    value::Value,
    vm::Trap,
};

mod conn;
mod raw;

pub(crate) use conn::Connections;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) use raw::stream_handle;

/// The default bound on every blocking net wait.
pub const NET_TIMEOUT: Duration = Duration::from_secs(3);

/// The decoded body cap of `net_recv` and of an `http_get` response.
pub const NET_CAP: usize = 1024 * 1024;

/// The raw read bound of an `http_get` response loop: the decoded cap
/// ([`NET_CAP`]) plus the allowance the chunk framing takes (size
/// lines, the gap a chunk's CRLF pair costs, the dropped trailers —
/// six raw bytes per data byte at the finest legal chunking). A memory
/// guard over the received bytes, never the refusal itself: the 1 MiB
/// cap reads the decoded body alone (`parse_response`).
pub(crate) const HTTP_RAW_BOUND: usize = NET_CAP * 8;

/// The default HTTP port when a URL names none.
const HTTP_PORT: u16 = 80;

/// The default HTTPS port when a URL names none.
const HTTPS_PORT: u16 = 443;

/// The read size of the `http_get` response loop (both the blocking
/// exchange and the parked machines' plaintext drains).
pub(crate) const HTTP_CHUNK: usize = 8192;

/// The poll interval of the blocking accept's bounded wait (std's
/// listener carries no OS accept timeout, so the non-blocking socket
/// polls to its deadline). The bridge's accept twin keeps the same cadence.
pub(crate) const ACCEPT_POLL: Duration = Duration::from_millis(1);

/// One non-blocking attempt's outcome: the completed (or failed) op, or
/// the would-block the caller parks on.
#[derive(Debug)]
pub(crate) enum NetAttempt<T> {
    /// The op ran: its result, success or failure.
    Done(Result<T, io::Error>),
    /// The op would block — the caller parks (the reactor owns the wait).
    Park,
}

/// What one OS call's failure says about its attempt: the call carried nothing
/// yet (`WouldBlock`), a host signal cut the syscall before it moved anything
/// (`Interrupted`), or the attempt's own failure. Neither of the first two is
/// the call's answer: a non-blocking attempt stands across a signal exactly as
/// it stands across a would-block, and a blocking call retries it (std's
/// `write_all`/`read_exact` retry the same errno).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AttemptSide {
    /// The call carried nothing yet: the wait re-arms on its
    /// level-triggered readiness, while a blocking socket's would-block is
    /// its configured timeout expiring.
    WouldBlock,
    /// A host signal cut the syscall with no bytes moved and no socket state
    /// changed.
    Interrupted,
    /// The attempt's own failure.
    Failed,
}

impl AttemptSide {
    /// Whether a parked wait stands on this side (its readiness reports
    /// again, and a signal moved nothing).
    #[must_use]
    pub(crate) fn stands(self) -> bool {
        matches!(self, Self::WouldBlock | Self::Interrupted)
    }
}

/// The side of one OS call's failure.
#[must_use]
pub(crate) fn attempt_side(err: &io::Error) -> AttemptSide {
    match err.kind() {
        ErrorKind::WouldBlock => AttemptSide::WouldBlock,
        ErrorKind::Interrupted => AttemptSide::Interrupted,
        _ => AttemptSide::Failed,
    }
}

// The test lever for a host signal: no portable call delivers one at a chosen
// point in a syscall, so a test arms a count and each OS call the natives make
// answers the synthesized `Interrupted` in place of its syscall.
#[cfg(test)]
thread_local! {
    /// The interrupts still armed on this thread.
    static ARMED_INTERRUPTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Arms `count` synthesized interrupts on this thread (see [`os_call`]).
#[cfg(test)]
pub(crate) fn inject_interrupts(count: usize) {
    ARMED_INTERRUPTS.with(|armed| armed.set(count));
}

/// One OS call, the test lever in front: an armed synthesized interrupt answers
/// in place of the syscall.
pub(crate) fn os_call<T>(call: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    #[cfg(test)]
    {
        let armed = ARMED_INTERRUPTS.with(std::cell::Cell::get);
        if armed > 0 {
            ARMED_INTERRUPTS.with(|left| left.set(armed - 1));
            return Err(io::Error::from(ErrorKind::Interrupted));
        }
    }
    call()
}

/// One started connect's outcome: the attempt that ran to an immediate
/// completion (loopback often connects at once), or the row that stands
/// in progress — the park's registration key.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[derive(Debug)]
pub(crate) enum NetConnectStart {
    /// The connect ran: the registered handle on success, the failure
    /// otherwise.
    Done(Result<i64, io::Error>),
    /// The connect stands in progress: the pending row's id.
    Pending(i64),
}

/// One parked connect's wake outcome (the staged machine's own, the
/// fetch machines' connect stage the same): the direction the row's
/// current stage still watches (the wait stands, its interest
/// re-aimed and its bound re-armed), or the machine's end — the
/// registered handle on success, the failure the class mapping reads
/// its class off.
#[derive(Debug)]
pub(crate) enum ConnectWake {
    /// The row's stage still waits: `watch` names the direction the
    /// next wake watches (the resolve stage's eventfd readability,
    /// the connect stage's writability).
    #[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
    Pending { watch: crate::reactor::Direction },
    /// The connect answered: the registered handle on success, the
    /// failure otherwise.
    Done(Result<i64, io::Error>),
}

/// One parked plain-http exchange's wake outcome: the direction the
/// next step watches (the wait stands, its interest re-aimed and its
/// bound re-armed), or the finished exchange — the parsed response, or
/// the failure the class mapping reads its class off.
#[derive(Debug)]
pub(crate) enum FetchWake {
    /// The machine advanced as far as the readiness took it; `watch`
    /// names the direction the next step waits on.
    #[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
    Pending { watch: crate::reactor::Direction },
    /// The exchange answered: the parsed response, or the failure (the
    /// transport closed either way).
    Done(Result<HttpResponse, io::Error>),
}

/// One parked accept-tls machine's wake outcome: the direction the
/// next step watches (the staged handshake [`crate::tls`]'s own
/// discipline — the accept's readable door first, the session's wants
/// after), or the machine's end — the accepted connection's registered
/// handle on success, the failure the class mapping reads its class
/// off (the accepted stream closing with the row either way).
#[derive(Debug)]
pub(crate) enum AcceptWake {
    /// The machine advanced as far as the readiness took it; `watch`
    /// names the direction the next step waits on.
    #[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
    Pending { watch: crate::reactor::Direction },
    /// The handshake answered: the registered connection on success,
    /// the failure otherwise.
    Done(Result<i64, io::Error>),
}

/// One parked plain-http exchange's machine: the staged connect (the
/// same row [`Connections::start_connect`] answers), the request bytes
/// still to write, and the response bytes read so far. The transport
/// is the machine's own — a connection id no binding owns, closed when
/// the exchange answers and closed by the table's drop if the VM goes
/// away first.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[derive(Debug)]
struct Fetch {
    /// The transport: the pending connect's row first, the registered
    /// connection once connected.
    conn: i64,
    /// Whether the connect completed and the transport registered.
    connected: bool,
    /// The request bytes still to write.
    out: Vec<u8>,
    /// The response bytes read so far.
    seen: Vec<u8>,
}

/// The server half's listener table: the sockets `net_listen` binds,
/// keyed by the monotonic handle ids it hands out. The same lifetime
/// rule as the connection table (see the module docs): VM state riding
/// the output sink, the sink's drop closing every listener still open
/// when the VM goes away. An accepted stream registers into the
/// connection table like a connecting one, so the accepted connection
/// owns the `net_handle` face in full — send, recv, and the closing
/// deinit.
#[derive(Debug)]
pub(crate) struct Listeners {
    bound: Vec<(i64, TcpListener)>,
    next_id: i64,
    timeout: Duration,
    /// Whether the parking discipline owns `net_accept`: a reactor
    /// installed on the VM flips this, and a bound listener answers
    /// would-block to the thread — never a block.
    parking: bool,
    /// The host's blocking-drive stop flag: a host without a reactor keeps the
    /// blocking rows, so its own signal helper flips this flag and the
    /// bounded poll observes it between rounds. A host that installs
    /// none keeps today's behavior — the flag stands false forever.
    stop: Arc<AtomicBool>,
}

impl Default for Listeners {
    fn default() -> Self {
        Self {
            bound: Vec::new(),
            next_id: 0,
            timeout: NET_TIMEOUT,
            parking: false,
            stop: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Listeners {
    /// Bounds the blocking accept wait from now on (the connection
    /// table's bound and this one set together, one `set_net_timeout`).
    pub(crate) fn set_timeout(&mut self, timeout: Duration) {
        self.timeout = timeout;
    }

    /// Installs the host's blocking-drive stop flag
    /// ([`crate::Vm::set_shutdown_flag`]).
    pub(crate) fn set_stop_flag(&mut self, stop: Arc<AtomicBool>) {
        self.stop = stop;
    }

    /// The host's stop flag, cloned for the bridge's accept twin: the offloaded poll keeps
    /// the blocking twin's own cut.
    pub(crate) fn stop_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stop)
    }

    /// The configured accept bound.
    #[must_use]
    pub(crate) fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Flips `net_accept` to the parking discipline (a reactor was
    /// installed on the VM): bound listeners go non-blocking now and
    /// at every later bind.
    pub(crate) fn enable_parking(&mut self) {
        self.parking = true;
        for (_, listener) in &mut self.bound {
            let _ = listener.set_nonblocking(true);
        }
    }

    /// Whether `net_accept` parks (a reactor is installed).
    pub(crate) fn parking(&self) -> bool {
        self.parking
    }

    /// Binds a listener on `host:port` without registering it: the
    /// first address that resolves and binds wins, the last bind error
    /// the report.
    pub(crate) fn open(host: &str, port: u16) -> io::Result<TcpListener> {
        let mut last = io::Error::new(ErrorKind::NotFound, "no address resolved");
        for addr in (host, port).to_socket_addrs()? {
            match TcpListener::bind(addr) {
                Ok(listener) => return Ok(listener),
                Err(err) => last = err,
            }
        }
        Err(last)
    }

    /// Registers `listener` and answers its handle. Used by
    /// `net_listen`.
    pub(crate) fn register(&mut self, listener: TcpListener) -> i64 {
        if self.parking {
            // the reactor owns readiness: a bound listener answers
            // would-block to the thread, never a block
            let _ = listener.set_nonblocking(true);
        }
        let id = self.next_id;
        self.next_id = id + 1;
        self.bound.push((id, listener));
        id
    }

    /// One non-blocking accept attempt on handle `lid`, `Park` when no
    /// connection stands ready. The parked twin of [`Listeners::accept`].
    pub(crate) fn try_accept(&mut self, lid: i64) -> NetAttempt<TcpStream> {
        let timeout = self.timeout;
        let Ok(listener) = self.listener(lid) else {
            return NetAttempt::Done(Err(unknown_listener(lid)));
        };
        let _ = listener.set_nonblocking(true);
        match os_call(|| listener.accept()) {
            Ok((stream, _)) => NetAttempt::Done(Ok(stream)),
            // a would-block is the readiness the wait re-arms on, and a host
            // signal moved nothing: neither is the attempt's answer
            Err(err) if attempt_side(&err).stands() => NetAttempt::Park,
            Err(err) => NetAttempt::Done(Err(normalize(err, timeout))),
        }
    }

    /// The bounded blocking accept on handle `lid`: std's listener carries no OS accept timeout, so
    /// the non-blocking socket polls to the configured deadline — the same bound every blocking net
    /// wait keeps, polled rather than waited because that is the only portable shape. The host's
    /// stop flag answers between rounds: a stopped drive answers the `Interrupted` marker the
    /// accept rows map to the shutdown trap, never a net failure span. A signal cutting the accept
    /// polls again like the would-block it is not: the attempt took nothing.
    pub(crate) fn accept(&mut self, lid: i64) -> io::Result<TcpStream> {
        self.accept_bounded(lid, self.timeout)
    }

    /// The bounded blocking accept under `bound` (the deadline member's
    /// own span, the plain accept's configured bound): the poll's line
    /// drawn at the nearer of the two, the hostile-host ceiling never
    /// loosened.
    pub(crate) fn accept_bounded(&mut self, lid: i64, bound: Duration) -> io::Result<TcpStream> {
        let timeout = bound.min(self.timeout);
        let stopped = self.stop.clone();
        let listener = self.listener(lid)?;
        let _ = listener.set_nonblocking(true);
        let deadline = std::time::Instant::now() + timeout;
        loop {
            if stopped.load(Ordering::Relaxed) {
                return Err(io::Error::new(ErrorKind::Interrupted, "host shutdown"));
            }
            match os_call(|| listener.accept()) {
                Ok((stream, _)) => {
                    // Windows hands the accepted socket the listener's
                    // non-blocking mode, so the blocking callers receive
                    // it back in blocking form
                    let _ = stream.set_nonblocking(false);
                    return Ok(stream);
                },
                Err(err) if attempt_side(&err).stands() => {
                    if std::time::Instant::now() >= deadline {
                        return Err(io::Error::new(
                            ErrorKind::TimedOut,
                            format!("timed out after {timeout:?}"),
                        ));
                    }
                    std::thread::sleep(ACCEPT_POLL);
                },
                Err(err) => return Err(normalize(err, timeout)),
            }
        }
    }

    /// A clone of handle `lid`'s listener for the threadpool bridge's accept twin: the
    /// duplicate shares the listening queue, so the thread takes the connection while the
    /// row stays in the table for `local_addr` and the close seam.
    pub(crate) fn clone_handle(&mut self, lid: i64) -> io::Result<TcpListener> {
        self.listener(lid)?.try_clone()
    }

    /// Closes handle `lid` and removes it from the table; later uses of
    /// the handle answer "unknown listener". Total and idempotent: an
    /// unknown handle is a no-op (the deinit pairing's contract).
    pub(crate) fn close(&mut self, lid: i64) {
        self.bound.retain(|(id, _)| *id != lid);
    }

    /// The OS-level handle of one bound listener, the reactor's
    /// registration key; `None` for an unknown handle (the caller's
    /// park then rides its deadline alone).
    pub(crate) fn raw_handle(&mut self, lid: i64) -> Option<crate::reactor::IoHandle> {
        let listener = self.listener(lid).ok()?;
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            Some(crate::reactor::IoHandle(
                u64::try_from(listener.as_raw_fd()).ok()?,
            ))
        }
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawSocket;
            Some(crate::reactor::IoHandle(listener.as_raw_socket()))
        }
        #[cfg(not(any(unix, windows)))]
        {
            None
        }
    }

    /// The listener of handle `lid`.
    fn listener(&mut self, lid: i64) -> io::Result<&mut TcpListener> {
        self.bound
            .iter_mut()
            .find(|(id, _)| *id == lid)
            .map(|(_, listener)| listener)
            .ok_or_else(|| unknown_listener(lid))
    }

    /// The bound listener's local address rendered "host:port" — the
    /// port-0 bind's report. Total: an unknown handle answers the
    /// empty string (the face's member never reaches it with a dead
    /// binding, the idempotent-close precedent's inert answer).
    #[must_use]
    pub(crate) fn local_addr(&mut self, lid: i64) -> String {
        match self.listener(lid) {
            Ok(listener) => listener
                .local_addr()
                .map(|addr| addr.to_string())
                .unwrap_or_default(),
            Err(_) => String::new(),
        }
    }
}

/// The "unknown connection" error, shared by every handle lookup.
fn unknown(conn: i64) -> io::Error {
    io::Error::other(format!("unknown connection {conn}"))
}

/// The "unknown listener" error, shared by every listener lookup.
fn unknown_listener(lid: i64) -> io::Error {
    io::Error::other(format!("unknown listener {lid}"))
}

/// The "unknown fetch" error: a parked exchange's row is gone (its
/// wait already ended through another door).
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn unknown_fetch(fetch: i64) -> io::Error {
    io::Error::other(format!("unknown fetch {fetch}"))
}

/// The "unknown accept" error: a parked accept-tls machine's row is
/// gone (its wait already ended through another door).
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn unknown_accept(accept: i64) -> io::Error {
    io::Error::other(format!("unknown accept {accept}"))
}

/// Renders a timed-out wait as its own detail instead of the OS's
/// "resource temporarily unavailable", so the `net_err` message says
/// what happened. The `TimedOut` kind survives the rewrite, so the
/// class mapping reads the class off the rendered error too.
pub(crate) fn normalize(err: io::Error, timeout: Duration) -> io::Error {
    match err.kind() {
        // read/write timeouts surface as EAGAIN on Unix, EWOULDBLOCK on
        // Windows; connect timeouts as ETIMEDOUT
        ErrorKind::TimedOut | ErrorKind::WouldBlock => {
            io::Error::new(ErrorKind::TimedOut, format!("timed out after {timeout:?}"))
        },
        _ => err,
    }
}

/// The class of one net failure: the `net_err` member the platform
/// discriminant answers by error class — every kind the classes
/// name lands on its tag, the rest folding into the `net_other` floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NetClass {
    /// A bounded wait expired (the `net_err` member `timeout`).
    Timeout,
    /// The peer refused the connection (the `net_err` member `refused`).
    Refused,
    /// The local address is already bound (`addr_in_use`).
    AddrInUse,
    /// A connection torn down mid-flight, reset or aborted (`reset`).
    Reset,
    /// Every failure no net class names portably (the `net_other`
    /// floor, alone carrying the OS message).
    Other,
}

impl NetClass {
    /// The platform discriminant the class answers.
    #[must_use]
    pub(crate) fn tag(self) -> u8 {
        match self {
            Self::Timeout => PLATFORM_NET_TIMEOUT,
            Self::Refused => PLATFORM_NET_REFUSED,
            Self::AddrInUse => PLATFORM_NET_ADDR_IN_USE,
            Self::Reset => PLATFORM_NET_RESET,
            Self::Other => PLATFORM_NET_OTHER,
        }
    }

    /// The class of one rendered failure: read, write, and connect
    /// timeouts are `timeout`, a refused connection `refused`, a bound
    /// address `addr_in_use`, a mid-flight teardown `reset`, and every
    /// other failure the `net_other` floor.
    #[must_use]
    pub(crate) fn of(err: &io::Error) -> Self {
        match err.kind() {
            ErrorKind::TimedOut | ErrorKind::WouldBlock => Self::Timeout,
            ErrorKind::ConnectionRefused => Self::Refused,
            ErrorKind::AddrInUse => Self::AddrInUse,
            ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted => Self::Reset,
            _ => Self::Other,
        }
    }
}

/// The net failure span: the class's discriminant with the message
/// `Ref` as the payload word.
pub(crate) fn net_err(
    heaps: &mut Heaps,
    class: NetClass,
    op: &str,
    target: &str,
    detail: &str,
) -> NativeResult {
    NativeResult::Tag {
        tag: class.tag(),
        payload: heaps.new_str(format!("{op} {target}: {detail}")),
    }
}

/// The `ok` span: the success value as the payload word.
pub(crate) fn ok(payload: Value) -> NativeResult {
    NativeResult::Tag {
        tag: PLATFORM_IO_OK,
        payload,
    }
}

/// The URL schemes the fetch bodies route on.
pub(crate) enum Scheme {
    /// Plain HTTP.
    Http,
    /// The tls capability's tier.
    Https,
    /// Neither.
    Other,
}

impl Scheme {
    /// The port the scheme defaults to when the URL names none: the
    /// plaintext and the TLS-wrapped HTTP port each scheme speaks.
    pub(crate) fn default_port(self) -> u16 {
        match self {
            Scheme::Https => HTTPS_PORT,
            // The plaintext port, and the never-routed arm's fallback:
            // `split_target` only sees a routed scheme.
            Scheme::Http | Scheme::Other => HTTP_PORT,
        }
    }
}

/// Splits `url` into its scheme and the rest (authority and path).
pub(crate) fn scheme_of(url: &str) -> (Scheme, &str) {
    if let Some(rest) = url.strip_prefix("https://") {
        (Scheme::Https, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (Scheme::Http, rest)
    } else {
        (Scheme::Other, url)
    }
}

/// Splits a scheme-routed URL rest into host, port, authority, and
/// path — the pieces both the plain and the TLS exchange address. The
/// scheme owns the port a URL names none with.
pub(crate) fn split_target(
    scheme: Scheme,
    rest: &str,
) -> Result<(String, u16, String, String), String> {
    let (authority, path) = match rest.find('/') {
        Some(at) => (rest[..at].to_owned(), rest[at..].to_owned()),
        None => (rest.to_owned(), "/".to_owned()),
    };
    let host = authority.split(':').next().unwrap_or_default().to_owned();
    let port = match authority.split_once(':') {
        // IPv6-literal authorities are out of scope at this tier
        Some((_, port)) => port
            .parse::<u16>()
            .map_err(|_| "invalid port in the URL".to_owned())?,
        None => scheme.default_port(),
    };
    Ok((host, port, authority, path))
}

/// The HTTP/1.0 request both exchanges write.
pub(crate) fn request(authority: &str, path: &str) -> String {
    format!("GET {path} HTTP/1.0\r\nHost: {authority}\r\nConnection: close\r\n\r\n")
}

/// One fetched HTTP response: the status line's code, the header
/// section (names lowercased, a repeated name keeping its last value),
/// and the body text.
#[derive(Debug, PartialEq)]
pub struct HttpResponse {
    /// The status code as sent (200, 404, ...).
    pub(crate) status: i64,
    /// The headers, names lowercased, in arrival order.
    pub(crate) headers: Vec<(String, String)>,
    /// The body text: close-delimited (a `Content-Length` bounding it:
    /// a shorter body is a short read, never a partial answer), the
    /// chunked framing decoded with its overhead free of the cap.
    pub(crate) body: String,
}

/// The shared request/response exchange: write the request, read to the
/// server's close-delimited end or past the raw read bound, parse the
/// response record. Generic over the stream so the TLS tier rides the same
/// discipline (its rustls stream honors the socket timeouts the
/// connection table installs). The failure channel keeps the
/// `io::Error` whole, so the caller reads the error class off it.
pub(crate) fn exchange<S>(
    stream: &mut S,
    request: &str,
    timeout: Duration,
) -> Result<HttpResponse, io::Error>
where
    S: Read + Write,
{
    stream
        .write_all(request.as_bytes())
        .and_then(|()| stream.flush())
        .map_err(|err| normalize(err, timeout))?;
    let mut response = Vec::new();
    loop {
        let mut chunk = [0; HTTP_CHUNK];
        match os_call(|| stream.read(&mut chunk)) {
            Ok(0) => break,
            Ok(n) => {
                response.extend_from_slice(&chunk[..n]);
                if response.len() > HTTP_RAW_BOUND {
                    return Err(over_cap());
                }
            },
            // a signal took no bytes from the socket: the read retries
            Err(err) if attempt_side(&err) == AttemptSide::Interrupted => {},
            Err(err) => return Err(normalize(err, timeout)),
        }
    }
    parse_response(&response)
}

/// The response's decode, the blocking exchange's and the parked
/// machine's shared finish: the status line and the header section
/// parse into the response record, the body the bytes after the header
/// terminator — the chunked coding decoding there (a declared
/// `Content-Length` standing down to the framing), an announced length
/// bounding it otherwise — refused without the terminator, past the
/// cap, over a status line that names no `HTTP/1.x` answer, over a body
/// that is not UTF-8, over a body shorter than its announced count or
/// its announced chunk, or over a coding this tier cannot decode.
pub fn parse_response(seen: &[u8]) -> Result<HttpResponse, io::Error> {
    // an interim answer precedes the final one and carries no body, so the
    // parse restarts past its header terminator; a protocol switch ends the
    // HTTP/1 exchange instead of preceding another answer (RFC 9110 15.2)
    let mut rest = seen;
    let (status, headers, body) = loop {
        let Some(at) = rest.windows(4).position(|w| w == b"\r\n\r\n") else {
            return Err(io::Error::other("malformed response: no header terminator"));
        };
        let (status, headers) = parse_head(&rest[..at])?;
        let body = &rest[at + 4..];
        match status {
            100..=199 if status != 101 => rest = body,
            101 => {
                return Err(io::Error::other(
                    "malformed response: 101 Switching Protocols answers no upgrade request",
                ));
            },
            _ => break (status, headers, body),
        }
    };
    // the codings read ahead of the Content-Length bound: the chunked
    // coding takes the body's extent over an announced length, and a
    // coding this tier does not decode refuses before any length reads
    let codings: Vec<&str> = headers
        .iter()
        .filter(|(name, _)| name == "transfer-encoding")
        .flat_map(|(_, value)| value.split(','))
        .map(str::trim)
        .filter(|coding| !coding.is_empty() && !coding.eq_ignore_ascii_case("identity"))
        .collect();
    let chunked = codings
        .last()
        .is_some_and(|last| last.eq_ignore_ascii_case("chunked"));
    // the codings a chunked decode leaves behind still stand between the
    // caller and the payload: `gzip, chunked` names gzip alone, a list
    // the chunked coding does not end names all of them
    let undecoded = if chunked { &codings[..codings.len() - 1] } else { &codings[..] };
    if !undecoded.is_empty() {
        return Err(io::Error::other(format!(
            "undecoded transfer coding {}",
            undecoded.join(", ")
        )));
    }
    let body = if chunked {
        decode_chunked(body)?
    } else {
        let mut announced: Option<usize> = None;
        for (_, len) in headers.iter().filter(|(name, _)| name == "content-length") {
            let len: usize = len
                .parse()
                .map_err(|_| io::Error::other("malformed response: Content-Length"))?;
            // a duplicate the rows disagree on leaves the body's extent ambiguous
            if let Some(before) = announced
                && before != len
            {
                return Err(io::Error::other(format!(
                    "conflicting Content-Length {before} and {len}"
                )));
            }
            announced = Some(len);
        }
        let bounded: &[u8] = match announced {
            // an announcement past the cap is over-cap whatever arrived,
            // so it refuses before the short read names the absurd count
            Some(len) if len > NET_CAP => return Err(over_cap()),
            // a body the received bytes do not reach is a short read: taking
            // the partial bytes as the whole answer would hand a caller a
            // silently cut payload, while bytes past the count belong to the
            // connection's next message
            Some(len) => {
                if body.len() < len {
                    return Err(io::Error::new(
                        ErrorKind::UnexpectedEof,
                        format!(
                            "response body truncated: announced {len} bytes, saw {}",
                            body.len()
                        ),
                    ));
                }
                &body[..len]
            },
            // close-delimited: the body is what arrived, the cap reading
            // it whole
            None if body.len() > NET_CAP => return Err(over_cap()),
            None => body,
        };
        bounded.to_owned()
    };
    let body = String::from_utf8(body)
        .map_err(|_| io::Error::other("invalid UTF-8 in the response body"))?;
    Ok(HttpResponse {
        status,
        headers,
        body,
    })
}

/// The cap refusal, the read loops' raw bound and the decode's decoded
/// bound naming one failure: the 1 MiB answers the decoded body alone,
/// the raw bound standing over it as the memory guard.
pub(crate) fn over_cap() -> io::Error {
    io::Error::other("response exceeds the 1 MiB cap")
}

/// The chunked transfer coding's decode: each size line reads hex (any
/// extension dropped), bounds its data bytes, and the CRLF after them
/// closes the chunk; the zero size ends the body and the trailer
/// section behind it drops whole. The cap reads the decoded bytes
/// alone — the framing costs nothing — so a chunk carrying the total
/// past [`NET_CAP`] refuses mid-decode, and a body cut before its
/// framing finishes is the short read an announced length answers.
pub fn decode_chunked(body: &[u8]) -> Result<Vec<u8>, io::Error> {
    let truncated = |detail: &str| {
        io::Error::new(
            ErrorKind::UnexpectedEof,
            format!("chunked body truncated: {detail}"),
        )
    };
    let malformed = |detail: &str| io::Error::other(format!("malformed response: {detail}"));
    let mut decoded: Vec<u8> = Vec::new();
    let mut rest = body;
    loop {
        let Some(at) = rest.windows(2).position(|w| w == b"\r\n") else {
            return Err(truncated("the chunk size line"));
        };
        let (line, after) = rest.split_at(at);
        // the size is the hex token an extension list may follow; the
        // extensions drop
        let size: usize = std::str::from_utf8(line)
            .ok()
            .and_then(|text| text.split(';').next())
            .map(str::trim)
            .and_then(|text| usize::from_str_radix(text, 16).ok())
            .ok_or_else(|| malformed("chunk size line"))?;
        rest = &after[2..];
        // the framing is free of the cap, so the bound reads the decoded
        // total the chunks carry
        if decoded
            .len()
            .checked_add(size)
            .is_none_or(|total| total > NET_CAP)
        {
            return Err(over_cap());
        }
        if size == 0 {
            // the trailer section drops whole: its rows run to the empty
            // line, and nothing behind it belongs to this answer
            if rest.starts_with(b"\r\n") {
                return Ok(decoded);
            }
            if !rest.windows(4).any(|w| w == b"\r\n\r\n") {
                return Err(truncated("the trailer section"));
            }
            return Ok(decoded);
        }
        if rest.len() < size {
            return Err(truncated(&format!(
                "announced {size} chunk bytes, saw {}",
                rest.len()
            )));
        }
        decoded.extend_from_slice(&rest[..size]);
        rest = &rest[size..];
        if rest.len() < 2 {
            return Err(truncated("the chunk's closing CRLF"));
        }
        if &rest[..2] != b"\r\n" {
            return Err(malformed("chunk framing"));
        }
        rest = &rest[2..];
    }
}

/// One response head: the status line's code and the header section's
/// rows with every name lowercased. The status line names an `HTTP/1.x`
/// answer, so another protocol's bytes (a peer's greeting, the TLS alert
/// a server answers a plaintext request) refuse instead of parsing as a
/// status.
fn parse_head(head: &[u8]) -> Result<(i64, Vec<(String, String)>), io::Error> {
    let text = |bytes: &[u8]| {
        String::from_utf8(bytes.to_owned())
            .map_err(|_| io::Error::other("malformed response: headers are not UTF-8"))
    };
    let (line, header_lines) = match head.windows(2).position(|w| w == b"\r\n") {
        Some(end) => (&head[..end], &head[end + 2..]),
        None => (head, &[][..]),
    };
    let line = text(line)?;
    let mut parts = line.split_whitespace();
    let version = parts.next().unwrap_or_default();
    let status = parts
        .next()
        .filter(|_| is_http_version(version))
        .and_then(|code| code.parse::<i64>().ok())
        .filter(|code| (100..600).contains(code))
        .ok_or_else(|| io::Error::other(format!("malformed response: status line {line:?}")))?;
    let mut headers = Vec::new();
    for line in text(header_lines)?.lines() {
        // a folded continuation line carries no field name, so it refuses like
        // any other line the section cannot read
        let Some((name, value)) = line.split_once(':') else {
            return Err(io::Error::other(format!(
                "malformed response: header line {line:?}"
            )));
        };
        headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
    }
    Ok((status, headers))
}

/// Whether the token is an `HTTP/1.x` version: this tier speaks HTTP/1
/// alone, and only HTTP/1 sends a text status line.
fn is_http_version(token: &str) -> bool {
    token
        .strip_prefix("HTTP/1.")
        .is_some_and(|minor| !minor.is_empty() && minor.bytes().all(|byte| byte.is_ascii_digit()))
}

/// The fetch's success answer: the response record as the union's
/// success member — the status word, the header map, the body `Ref` —
/// under the ok discriminant. The map's rows take their own counts, so
/// each staged key and value releases its construction claim to the
/// map's edge.
pub(crate) fn resp_answer(heaps: &mut Heaps, resp: HttpResponse) -> NativeResult {
    let headers = heaps.new_map();
    let Value::Ref(map) = headers else {
        unreachable!("a fresh map is its reference word")
    };
    for (name, value) in resp.headers {
        let key = heaps.new_str(name);
        let Value::Ref(key_word) = key else {
            unreachable!("a fresh string is its reference word")
        };
        let val = heaps.new_str(value);
        let Value::Ref(val_word) = val else {
            unreachable!("a fresh string is its reference word")
        };
        heaps
            .set_map(map, key, &[val])
            .expect("a fresh map stores every row");
        heaps.release_claim(key_word);
        heaps.release_claim(val_word);
    }
    NativeResult::Span {
        tag: PLATFORM_IO_OK,
        payload: vec![Value::I64(resp.status), headers, heaps.new_str(resp.body)],
    }
}

/// `net_connect(host: string, port: int) -> int | net_err`: opens a
/// timeout-bounded TCP connection and answers its handle.
pub(crate) fn net_connect_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let host = heaps.str_at(ref_arg(args, 0)?)?.to_owned();
    let port = i64_arg(args, 1)?;
    let Some(port) = u16::try_from(port).ok() else {
        // an argument the vocabulary cannot spell names no net class:
        // `refused` is a peer's connection refusal, so the guard folds
        // into the floor (the process face's `max_bytes` guard alike)
        return Ok(net_err(
            heaps,
            NetClass::Other,
            "net_connect",
            &format!("{host}:{port}"),
            "port out of range",
        ));
    };
    let target = format!("{host}:{port}");
    // the completion driver's twin: the dial parks, the twin owning the whole exchange
    // (its own resolution, then the blocking open below) on its own thread — the wait
    // names no table row and arms no wheel entry, the twin's configured bound its line
    if out.bridge_active() {
        return Ok(NativeResult::Park(crate::sched::WorldWait::owned_connect(
            &host, port,
        )));
    }
    // the parked twin: a reactor owns
    // readiness, so the connect rides the raw OS socket —
    // non-blocking, EINPROGRESS parked on the writability the
    // completion reports, the completion probe the socket's own
    // state. The unix drivers' own (Linux's epoll, macOS's kqueue);
    // any other host keeps the blocking twin under any reactor.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        if out.net().parking() {
            return match out.net().start_connect(&host, port) {
                NetConnectStart::Done(Ok(conn)) => Ok(ok(Value::I64(conn))),
                NetConnectStart::Done(Err(err)) => Ok(net_err(
                    heaps,
                    NetClass::of(&err),
                    "net_connect",
                    &target,
                    &err.to_string(),
                )),
                NetConnectStart::Pending(conn) => {
                    let deadline = std::time::Instant::now() + out.net().timeout();
                    Ok(NativeResult::Park(crate::sched::WorldWait::connect(
                        conn, target, deadline,
                    )))
                },
            };
        }
    }
    match out.net().open(&host, port) {
        Ok(stream) => {
            let id = out.net().register(stream);
            Ok(ok(Value::I64(id)))
        },
        Err(err) => Ok(net_err(
            heaps,
            NetClass::of(&err),
            "net_connect",
            &target,
            &err.to_string(),
        )),
    }
}

/// `net_send(conn: int, data: string) -> unit | net_err`.
pub(crate) fn net_send_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let conn = i64_arg(args, 0)?;
    let data = heaps.str_at(ref_arg(args, 1)?)?.as_bytes().to_vec();
    send_impl(heaps, out, conn, "net_send", data, None)
}

/// `net_send_raw(conn: int, data: bytes) -> unit | net_err`: the binary
/// twin, the payload the bytes as they stand.
pub(crate) fn net_send_raw_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let conn = i64_arg(args, 0)?;
    let data = heaps.bytes_at(ref_arg(args, 1)?)?.to_vec();
    send_impl(heaps, out, conn, "net_send_raw", data, None)
}

/// The send's shared body: the bridge's offloaded drain, the parking
/// attempt, or the blocking twin, over the staged bytes. `bound` (the
/// deadline members' own) replaces the configured wait bound where the
/// discipline parks, and re-arms the blocking twin's one drain.
// the send twins tail-call through one seam sharing the native
// signature
#[allow(clippy::unnecessary_wraps)]
fn send_impl(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    conn: i64,
    op: &'static str,
    data: Vec<u8>,
    bound: Option<Duration>,
) -> Result<NativeResult, Trap> {
    if out.bridge_active() && !out.net().is_tls_row(conn) {
        // the threadpool bridge: the full drain on the socket's clone runs on a side
        // thread (the staged bytes copied once, the frame's own word keeping its count)
        let wait = if let Some(bound) = bound {
            crate::sched::WorldWait::send_bounded(conn, data, bound)
        } else {
            let deadline = std::time::Instant::now() + out.net().timeout();
            crate::sched::WorldWait::send(conn, data, deadline)
        };
        return Ok(NativeResult::Park(wait));
    }
    if out.net().parking() {
        // the parking discipline: drain what the buffer takes now, park
        // on the remainder (the staged bytes copied once; the frame's
        // own word keeps its count where it stood)
        let mut pending = data;
        return match out.net().try_send(conn, &mut pending) {
            NetAttempt::Done(Ok(())) => Ok(ok(Value::I64(0))),
            NetAttempt::Done(Err(err)) => Ok(net_err(
                heaps,
                NetClass::of(&err),
                op,
                &conn.to_string(),
                &err.to_string(),
            )),
            NetAttempt::Park => {
                let wait = if let Some(bound) = bound {
                    crate::sched::WorldWait::send_bounded(conn, pending, bound)
                } else {
                    let deadline = std::time::Instant::now() + out.net().timeout();
                    crate::sched::WorldWait::send(conn, pending, deadline)
                };
                Ok(NativeResult::Park(wait))
            },
        };
    }
    let sent = match bound {
        // the blocking twin: the source's bound re-arms the one call's
        // write timeout (clamped to the configured ceiling), the
        // configured bound restored whichever door the drain leaves by
        Some(bound) => out.net().send_bounded(conn, &data, bound),
        None => out.net().send(conn, &data),
    };
    match sent {
        // the payload word is the inert unit word, like write_file's
        Ok(()) => Ok(ok(Value::I64(0))),
        Err(err) => Ok(net_err(
            heaps,
            NetClass::of(&err),
            op,
            &conn.to_string(),
            &err.to_string(),
        )),
    }
}

/// `net_send_deadline(conn: int, nanos: int, data: string) -> unit |
/// net_err`: the drain under a source-supplied bound — the wheel fires
/// the parked wait at the bound, answering the net taxonomy's own
/// timeout class. A non-positive bound answers the timeout span at
/// once, no wait.
pub(crate) fn net_send_deadline_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    deadline_send_impl(heaps, out, args, "net_send_deadline", Face::Text)
}

/// `net_send_raw_deadline(conn: int, nanos: int, data: bytes) -> unit |
/// net_err`: the binary send's deadline twin.
pub(crate) fn net_send_raw_deadline_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    deadline_send_impl(heaps, out, args, "net_send_raw_deadline", Face::Raw)
}

/// The send faces the deadline body stages its payload over.
#[derive(Clone, Copy)]
enum Face {
    /// The string payload's read.
    Text,
    /// The bytes payload's read.
    Raw,
}

/// The deadline send's shared body: the immediate expiry, then the
/// ordinary staging (the payload read past the nanos argument) into
/// `send_impl` with the bound riding.
fn deadline_send_impl(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
    op: &'static str,
    face: Face,
) -> Result<NativeResult, Trap> {
    let conn = i64_arg(args, 0)?;
    let nanos = i64_arg(args, 1)?;
    let bound = Duration::from_nanos(nanos.cast_unsigned());
    if nanos <= 0 {
        return Ok(expired(heaps, op, &conn.to_string(), bound));
    }
    let data = match face {
        Face::Text => heaps.str_at(ref_arg(args, 2)?)?.as_bytes().to_vec(),
        Face::Raw => heaps.bytes_at(ref_arg(args, 2)?)?.to_vec(),
    };
    send_impl(heaps, out, conn, op, data, Some(bound))
}

/// `net_recv(conn: int, max_bytes: int) -> string | net_err`: one read of
/// at most `max_bytes` bytes (clamped to [`NET_CAP`]); the empty string
/// is an orderly close, an invalid-UTF-8 payload the `utf8_err` tag.
pub(crate) fn net_recv_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    recv_impl(heaps, out, args, "net_recv", false, None, 1)
}

/// `net_recv_raw(conn: int, max_bytes: int) -> bytes | net_err`: the
/// binary twin, one read of at most `max_bytes` bytes answering the
/// payload as it arrived.
pub(crate) fn net_recv_raw_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    recv_impl(heaps, out, args, "net_recv_raw", true, None, 1)
}

/// `net_recv_deadline(conn: int, nanos: int, max_bytes: int) -> string |
/// net_err | utf8_err`: the read under a source-supplied bound — the
/// wheel fires the parked wait at the bound, answering the net
/// taxonomy's own timeout class. A non-positive bound answers the
/// timeout span at once, no wait (the chan deadline members' rule).
pub(crate) fn net_recv_deadline_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    deadline_recv_impl(heaps, out, args, "net_recv_deadline", false)
}

/// `net_recv_raw_deadline(conn: int, nanos: int, max_bytes: int) ->
/// bytes | net_err`: the binary read's deadline twin.
pub(crate) fn net_recv_raw_deadline_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    deadline_recv_impl(heaps, out, args, "net_recv_raw_deadline", true)
}

/// The deadline read's shared body: the immediate expiry, then the
/// ordinary read with the source's bound riding.
fn deadline_recv_impl(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
    op: &'static str,
    raw: bool,
) -> Result<NativeResult, Trap> {
    let conn = i64_arg(args, 0)?;
    let nanos = i64_arg(args, 1)?;
    let bound = Duration::from_nanos(nanos.cast_unsigned());
    if nanos <= 0 {
        return Ok(expired(heaps, op, &conn.to_string(), bound));
    }
    recv_impl(heaps, out, args, op, raw, Some(bound), 2)
}

/// The read's shared body: the bridge's offloaded read, the parking
/// attempt, or the blocking twin, the answer the string or the bytes
/// face. `bound` (the deadline members' own) replaces the configured
/// wait bound where the discipline parks, and re-arms the blocking
/// twin's one read.
fn recv_impl(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
    op: &'static str,
    raw: bool,
    bound: Option<Duration>,
    max_at: usize,
) -> Result<NativeResult, Trap> {
    let conn = i64_arg(args, 0)?;
    // the plain recv's max rides the second argument, the deadline
    // twins' own max the third (the deadline word holds the second)
    let max = i64_arg(args, max_at)?;
    if max < 1 {
        return Ok(net_err(
            heaps,
            NetClass::Other,
            op,
            &conn.to_string(),
            "max_bytes must be positive",
        ));
    }
    let max = usize::try_from(max).unwrap_or(NET_CAP).min(NET_CAP);
    if out.bridge_active() && !out.net().is_tls_row(conn) {
        // the threadpool bridge: one blocking read on the socket's clone runs on a side
        // thread, its answer staged at this call site; a session-backed row keeps the
        // blocking twin below (no thread-side completion twin exists for a rustls session)
        let wait = if let Some(bound) = bound {
            crate::sched::WorldWait::recv_bounded(conn, max, raw, bound)
        } else {
            let deadline = std::time::Instant::now() + out.net().timeout();
            if raw {
                crate::sched::WorldWait::recv_raw(conn, max, deadline)
            } else {
                crate::sched::WorldWait::recv(conn, max, deadline)
            }
        };
        return Ok(NativeResult::Park(wait));
    }
    if out.net().parking() {
        // the parking discipline: one non-blocking attempt, the
        // would-block answered as the park request (the scheduler owns
        // the wait, the deadline the source's bound or the configured one)
        return match out.net().try_recv(conn, max) {
            NetAttempt::Done(Ok(bytes)) => Ok(recv_answer(heaps, raw, bytes)),
            NetAttempt::Done(Err(err)) => Ok(net_err(
                heaps,
                NetClass::of(&err),
                op,
                &conn.to_string(),
                &err.to_string(),
            )),
            NetAttempt::Park => {
                let wait = if let Some(bound) = bound {
                    crate::sched::WorldWait::recv_bounded(conn, max, raw, bound)
                } else {
                    let deadline = std::time::Instant::now() + out.net().timeout();
                    if raw {
                        crate::sched::WorldWait::recv_raw(conn, max, deadline)
                    } else {
                        crate::sched::WorldWait::recv(conn, max, deadline)
                    }
                };
                Ok(NativeResult::Park(wait))
            },
        };
    }
    let bytes = match match bound {
        // the blocking twin: the source's bound re-arms the one call's
        // read timeout (clamped to the configured ceiling), the
        // configured bound restored whichever door the read leaves by
        Some(bound) => out.net().recv_bounded(conn, max, bound),
        None => out.net().recv(conn, max),
    } {
        Ok(bytes) => bytes,
        Err(err) => {
            return Ok(net_err(
                heaps,
                NetClass::of(&err),
                op,
                &conn.to_string(),
                &err.to_string(),
            ));
        },
    };
    Ok(recv_answer(heaps, raw, bytes))
}

/// The deadline members' non-positive bound answer: the timeout class
/// span at once, no wait (the chan deadline members' own rule), the
/// rendered bound the one the caller named.
fn expired(heaps: &mut Heaps, op: &'static str, target: &str, bound: Duration) -> NativeResult {
    net_err(
        heaps,
        NetClass::Timeout,
        op,
        target,
        &format!("timed out after {bound:?}"),
    )
}

/// The recv's answer shape, shared by the blocking path, the parked
/// wake, and the bridge's completion: the raw face answers the bytes as
/// they arrived; the string face validates UTF-8, an invalid payload
/// the taxonomy's own `utf8_err` tag — never a net class, never
/// silently mangled text.
pub(crate) fn recv_answer(heaps: &mut Heaps, raw: bool, bytes: Vec<u8>) -> NativeResult {
    if raw {
        return ok(heaps.new_bytes(bytes.into_boxed_slice()));
    }
    match String::from_utf8(bytes) {
        Ok(text) => ok(heaps.new_str(text)),
        Err(_) => NativeResult::Tag {
            tag: PLATFORM_UTF8_ERR,
            payload: heaps.new_str("net_recv: invalid UTF-8 in the received bytes".to_owned()),
        },
    }
}

/// `net_close(conn: int) -> ()`: the raw close seam the stdlib's
/// ds-source `close_conn` handler and the `net_handle` struct's deinit
/// call — removes the handle, closing the socket. Total and idempotent:
/// an unknown handle is a no-op (mirroring `close_raw`, so a deinit
/// firing on an already-closed handle stays clean). The close notes
/// the handle for the wake door: a parked wait on it wakes now, its deadline
/// never the line.
#[allow(clippy::unnecessary_wraps)]
pub(crate) fn net_close_fn(
    _heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    if let Value::I64(conn) = args.first().copied().unwrap_or(Value::I64(0)) {
        out.net().close(conn);
        out.note_closed(crate::sched::CloseSeam::NetConn, conn);
    }
    // the inert unit word
    Ok(NativeResult::Word(Value::I64(0)))
}

/// `net_listen(host: string, port: int) -> int | net_err`: binds a
/// listener on `host:port` and answers its handle. The bound failure
/// classes land on their tags (`addr_in_use` among them), and the
/// ambient's `net_listener | net_err` spelling hands them to the
/// caller instead of halting.
pub(crate) fn net_listen_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let host = heaps.str_at(ref_arg(args, 0)?)?.to_owned();
    let port = i64_arg(args, 1)?;
    let Some(port) = u16::try_from(port).ok() else {
        return Ok(net_err(
            heaps,
            NetClass::Other,
            "net_listen",
            &format!("{host}:{port}"),
            "port out of range",
        ));
    };
    let target = format!("{host}:{port}");
    match Listeners::open(&host, port) {
        Ok(listener) => Ok(ok(Value::I64(out.listeners().register(listener)))),
        Err(err) => Ok(net_err(
            heaps,
            NetClass::of(&err),
            "net_listen",
            &target,
            &err.to_string(),
        )),
    }
}

/// `net_accept(lid: int) -> int | net_err`: takes one pending
/// connection off the bound listener, registering the accepted stream
/// into the connection table so it owns the `net_handle` face in full.
/// Under an installed reactor the accept parks on the listener's
/// readability (the wake performing the accept) with no deadline — the
/// signal is the quiet accept's backstop, every other op's deadline
/// discipline unchanged; otherwise
/// the wait blocks the thread, bounded by the configured net timeout,
/// and the host's stop flag answers the shutdown trap between the
/// poll's rounds.
pub(crate) fn net_accept_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let lid = i64_arg(args, 0)?;
    let target = lid.to_string();
    if out.bridge_active() {
        // the threadpool bridge: the blocking accept's bounded poll runs on a side
        // thread over the listener's clone, so the drive keeps running its other fibers
        return Ok(NativeResult::Park(crate::sched::WorldWait::accept(lid)));
    }
    if out.listeners().parking() {
        return match out.listeners().try_accept(lid) {
            NetAttempt::Done(Ok(stream)) => Ok(ok(Value::I64(out.net().register(stream)))),
            NetAttempt::Done(Err(err)) => Ok(net_err(
                heaps,
                NetClass::of(&err),
                "net_accept",
                &target,
                &err.to_string(),
            )),
            NetAttempt::Park => Ok(NativeResult::Park(crate::sched::WorldWait::accept(lid))),
        };
    }
    match out.listeners().accept(lid) {
        Ok(stream) => Ok(ok(Value::I64(out.net().register(stream)))),
        Err(err) if err.kind() == ErrorKind::Interrupted => Err(Trap::Shutdown),
        Err(err) => Ok(net_err(
            heaps,
            NetClass::of(&err),
            "net_accept",
            &target,
            &err.to_string(),
        )),
    }
}

/// `net_accept_deadline(lid: int, nanos: int) -> int | net_err`: the
/// accept under a source-supplied bound — the wheel arms (the plain
/// accept's park is the one unbounded wait, the signal its backstop),
/// the fired wait answering the net taxonomy's own timeout class at the
/// generic deadline door. A non-positive bound answers the timeout span
/// at once, no park.
pub(crate) fn net_accept_deadline_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let lid = i64_arg(args, 0)?;
    let nanos = i64_arg(args, 1)?;
    let bound = Duration::from_nanos(nanos.cast_unsigned());
    let target = lid.to_string();
    if nanos <= 0 {
        return Ok(expired(heaps, "net_accept_deadline", &target, bound));
    }
    if out.bridge_active() {
        // the threadpool bridge: the bounded blocking accept runs on a side thread, the
        // twin's own bound the source's
        return Ok(NativeResult::Park(crate::sched::WorldWait::accept_bounded(
            lid, bound,
        )));
    }
    if out.listeners().parking() {
        return match out.listeners().try_accept(lid) {
            NetAttempt::Done(Ok(stream)) => Ok(ok(Value::I64(out.net().register(stream)))),
            NetAttempt::Done(Err(err)) => Ok(net_err(
                heaps,
                NetClass::of(&err),
                "net_accept_deadline",
                &target,
                &err.to_string(),
            )),
            NetAttempt::Park => Ok(NativeResult::Park(crate::sched::WorldWait::accept_bounded(
                lid, bound,
            ))),
        };
    }
    match out.listeners().accept_bounded(lid, bound) {
        Ok(stream) => Ok(ok(Value::I64(out.net().register(stream)))),
        Err(err) if err.kind() == ErrorKind::Interrupted => Err(Trap::Shutdown),
        Err(err) => Ok(net_err(
            heaps,
            NetClass::of(&err),
            "net_accept_deadline",
            &target,
            &err.to_string(),
        )),
    }
}

/// `net_listener_close(lid: int) -> ()`: the raw idempotent-close seam
/// the `net_listener` deinit pairs with, `net_close`'s own contract —
/// the close noting the listener for the wake door, so a parked
/// accept on it ends now instead of at its (unbounded) park.
#[allow(clippy::unnecessary_wraps)]
pub(crate) fn net_listener_close_fn(
    _heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    if let Value::I64(lid) = args.first().copied().unwrap_or(Value::I64(0)) {
        out.listeners().close(lid);
        out.note_closed(crate::sched::CloseSeam::NetListener, lid);
    }
    // the inert unit word
    Ok(NativeResult::Word(Value::I64(0)))
}

/// `net_local_addr(lid: int) -> string`: the bound listener's local
/// address ("host:port") — the raw seam the ds-source `local_addr`
/// handler reads the id word out to call, the port-0 bind's report
/// (the face's one address op).
#[allow(clippy::unnecessary_wraps)]
pub(crate) fn net_local_addr_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let lid = i64_arg(args, 0)?;
    let addr = out.listeners().local_addr(lid);
    Ok(NativeResult::Word(heaps.new_str(addr)))
}

/// `http_get(url: string) -> http_resp | net_err`: the plain body a
/// tls-omitting host serves — HTTP/1.0 over TCP only, an `https://` URL
/// answered by the unprovided-capability `net_err`. The answer is the
/// response record (status, headers, body), a non-2xx status data the
/// caller branches on, a transport failure the class mapping names. See
/// the module docs for the tier decision and [`crate::tls`] for the
/// routing body a tls-providing host serves.
pub(crate) fn http_get_fn(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    args: &[Value],
) -> Result<NativeResult, Trap> {
    let url = heaps.str_at(ref_arg(args, 0)?)?.to_owned();
    // the threadpool bridge: the owned exchange opens its own connection on a side thread;
    // the plain leg only, https keeping the tls tier's own op
    if out.bridge_active()
        && let (Scheme::Http, _) = scheme_of(&url)
    {
        return Ok(NativeResult::Park(crate::sched::WorldWait::owned_fetch(
            "http_get", &url, false,
        )));
    }
    // the plain exchange rides the parked machine under a reactor (the
    // staged connect `net_connect` parks on); https keeps the tls
    // tier's own body
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        let (scheme, rest) = scheme_of(&url);
        if out.net().parking() && matches!(scheme, Scheme::Http) {
            return parked_plain_fetch(heaps, out, rest, &url);
        }
    }
    let (scheme, rest) = scheme_of(&url);
    let fetched = match scheme {
        Scheme::Http => plain_fetch(out, rest),
        Scheme::Https => Err(io::Error::other(
            "https refused: the platform does not provide the tls capability",
        )),
        Scheme::Other => Err(io::Error::other("unsupported URL scheme (http:// only)")),
    };
    match fetched {
        Ok(response) => Ok(resp_answer(heaps, response)),
        Err(err) => Ok(net_err(
            heaps,
            NetClass::of(&err),
            "http_get",
            &url,
            &err.to_string(),
        )),
    }
}

/// The plain exchange a scheme-split URL rest names: open the bounded
/// TCP connection, run the one request/response exchange, answer the
/// parsed record.
fn plain_fetch(out: &mut OutputSink, rest: &str) -> Result<HttpResponse, io::Error> {
    let (host, port, authority, path) =
        split_target(Scheme::Http, rest).map_err(io::Error::other)?;
    let net = out.net();
    let timeout = net.timeout();
    let mut stream = net.open(&host, port)?;
    exchange(&mut stream, &request(&authority, &path), timeout)
}

/// The parked plain-fetch entry both fetch bodies share (the plain
/// `http_get` and the tls routing body's http leg): the URL's pieces
/// resolve, the staged connect and the request bytes form the exchange
/// machine, and the wakes (or the deadline) answer — an immediate
/// start failure here, everything else through the scheduler.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[allow(clippy::unnecessary_wraps)]
pub(crate) fn parked_plain_fetch(
    heaps: &mut Heaps,
    out: &mut OutputSink,
    rest: &str,
    url: &str,
) -> Result<NativeResult, Trap> {
    let (host, port, authority, path) = match split_target(Scheme::Http, rest) {
        Ok(parts) => parts,
        Err(detail) => return Ok(net_err(heaps, NetClass::Other, "http_get", url, &detail)),
    };
    let request = request(&authority, &path);
    match out.net().start_fetch(&host, port, request) {
        Ok(fetch) => {
            let deadline = std::time::Instant::now() + out.net().timeout();
            Ok(NativeResult::Park(crate::sched::WorldWait::fetch(
                fetch,
                url.to_owned(),
                deadline,
            )))
        },
        Err(err) => Ok(net_err(
            heaps,
            NetClass::of(&err),
            "http_get",
            url,
            &err.to_string(),
        )),
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    use std::net::SocketAddr;

    use ds_abi::SlotType;

    use super::*;
    use crate::{
        fiber::FIBER_ROOT,
        object::{MapHit, Objects},
        value::RefId,
    };

    /// The port a URL names none with belongs to its scheme: an
    /// `https` rest defaults 443, an `http` rest 80, an explicit port
    /// wins over both defaults, and the path split rides unchanged.
    #[test]
    fn the_scheme_owns_the_default_port() {
        let (host, port, authority, path) =
            split_target(Scheme::Https, "example.com/a?b").expect("an https rest resolves");
        assert_eq!(
            (host.as_str(), port, authority.as_str(), path.as_str()),
            ("example.com", 443, "example.com", "/a?b")
        );
        let (host, port, _, path) =
            split_target(Scheme::Http, "example.com").expect("an http rest resolves");
        assert_eq!(
            (host.as_str(), port, path.as_str()),
            ("example.com", 80, "/")
        );
        let (_, port, ..) =
            split_target(Scheme::Https, "example.com:8443/").expect("an explicit port resolves");
        assert_eq!(port, 8443);
        let (_, port, ..) =
            split_target(Scheme::Http, "example.com:8080").expect("an explicit port resolves");
        assert_eq!(port, 8080);
        assert!(split_target(Scheme::Http, "example.com:notaport").is_err());
    }

    /// The timeout discipline: a never-answering socket yields the
    /// timeout detail, not the OS's EAGAIN rendering, and the class
    /// mapping reads the timeout class off the rendered error.
    #[test]
    fn timeouts_render_as_timed_out() {
        let err = normalize(
            io::Error::from(ErrorKind::WouldBlock),
            Duration::from_millis(250),
        );
        assert_eq!(err.to_string(), "timed out after 250ms");
        assert_eq!(NetClass::of(&err), NetClass::Timeout);
    }

    /// A body shorter than its announced `Content-Length` is the short
    /// read it is, never the partial bytes as the whole answer; an exact
    /// body answers, and bytes past the count are the next message's.
    #[test]
    fn a_truncated_body_refuses_its_short_read() {
        let short = b"HTTP/1.0 200 OK\r\nContent-Length: 12\r\n\r\nshort".to_vec();
        let err = parse_response(&short).expect_err("5 bytes never answer a 12-byte body");
        assert_eq!(err.kind(), ErrorKind::UnexpectedEof);
        assert_eq!(
            err.to_string(),
            "response body truncated: announced 12 bytes, saw 5"
        );
        assert_eq!(
            NetClass::of(&err),
            NetClass::Other,
            "a truncation no net class names folds into the floor"
        );
        let exact = b"HTTP/1.0 200 OK\r\nContent-Length: 5\r\n\r\nhello".to_vec();
        assert_eq!(
            parse_response(&exact).expect("an exact body answers").body,
            "hello"
        );
        let trailing = b"HTTP/1.0 200 OK\r\nContent-Length: 5\r\n\r\nhelloNEXT".to_vec();
        assert_eq!(
            parse_response(&trailing)
                .expect("bytes past the count are the next message's")
                .body,
            "hello"
        );
    }

    /// The widened error-class mapping: every kind a class
    /// names lands on its own discriminant, and the kinds no class names
    /// portably fold into the `net_other` floor.
    #[test]
    fn net_classes_map_kinds_and_fold_the_floor() {
        assert_eq!(
            NetClass::of(&io::Error::from(ErrorKind::TimedOut)),
            NetClass::Timeout
        );
        assert_eq!(
            NetClass::of(&io::Error::from(ErrorKind::ConnectionRefused)),
            NetClass::Refused
        );
        assert_eq!(
            NetClass::of(&io::Error::from(ErrorKind::AddrInUse)),
            NetClass::AddrInUse
        );
        assert_eq!(
            NetClass::of(&io::Error::from(ErrorKind::ConnectionReset)),
            NetClass::Reset
        );
        assert_eq!(
            NetClass::of(&io::Error::from(ErrorKind::ConnectionAborted)),
            NetClass::Reset
        );
        // no class names a DNS miss or an unknown handle portably
        assert_eq!(
            NetClass::of(&io::Error::from(ErrorKind::NotFound)),
            NetClass::Other
        );
        assert_eq!(
            NetClass::of(&io::Error::other("unknown connection 7")),
            NetClass::Other
        );
    }

    /// An unknown handle is the same error everywhere a handle is used —
    /// and the close of one stays the idempotent no-op.
    #[test]
    fn unknown_handles_answer_unknown_connection() {
        let mut conns = Connections::default();
        let err = conns.send(7, b"x").expect_err("handle 7 was never opened");
        assert_eq!(err.to_string(), "unknown connection 7");
        conns.close(7);
    }

    /// The deadline members' non-positive bound answers the timeout
    /// class span at once — no wait, no socket reached — the rendered
    /// bound the one the caller named.
    #[test]
    fn a_non_positive_deadline_answers_the_timeout_span_at_once() {
        let mut objects = Objects::new(FIBER_ROOT);
        let mut fibers: Vec<crate::fiber::Fiber> = Vec::new();
        let mut claims: Vec<crate::claims::ClaimTable> = vec![crate::claims::ClaimTable::default()];
        let mut heaps = Heaps::new(FIBER_ROOT, &mut objects, &mut fibers, &mut claims, true);
        let mut out = OutputSink::captured();
        for (op, answer) in [
            (
                "net_recv_deadline",
                net_recv_deadline_fn(&mut heaps, &mut out, &[
                    Value::I64(7),
                    Value::I64(0),
                    Value::I64(64),
                ]),
            ),
            (
                "net_send_deadline",
                net_send_deadline_fn(&mut heaps, &mut out, &[
                    Value::I64(7),
                    Value::I64(-5),
                    Value::I64(0),
                ]),
            ),
            (
                "net_accept_deadline",
                net_accept_deadline_fn(&mut heaps, &mut out, &[Value::I64(7), Value::I64(0)]),
            ),
        ] {
            let Ok(NativeResult::Tag {
                tag,
                payload: Value::Ref(message),
            }) = answer
            else {
                panic!("{op}'s zero bound answers the failure span")
            };
            assert_eq!(
                tag, PLATFORM_NET_TIMEOUT,
                "{op}'s zero bound is the timeout class"
            );
            let message = heaps.str_at(message).expect("the message reads");
            assert!(
                message.contains("timed out after"),
                "{op}'s span names the cut: {message}"
            );
        }
    }

    /// The argument guards answer the `net_other` floor: a port the
    /// vocabulary cannot spell and a non-positive read bound name no net
    /// class — `refused` is a peer's connection refusal, so a caller's
    /// own argument answering it would mislabel a local bug as a remote
    /// one. No case reaches a socket.
    #[test]
    fn argument_guards_floor_on_net_other() {
        let mut objects = Objects::new(FIBER_ROOT);
        let mut fibers: Vec<crate::fiber::Fiber> = Vec::new();
        let mut claims: Vec<crate::claims::ClaimTable> = vec![crate::claims::ClaimTable::default()];
        let mut heaps = Heaps::new(FIBER_ROOT, &mut objects, &mut fibers, &mut claims, true);
        let mut out = OutputSink::captured();
        let host = Value::Ref(RefId::new(
            FIBER_ROOT,
            heaps.current().intern("example.invalid"),
        ));
        for (op, answer) in [
            (
                "net_connect",
                net_connect_fn(&mut heaps, &mut out, &[host, Value::I64(70_000)]),
            ),
            (
                "net_listen",
                net_listen_fn(&mut heaps, &mut out, &[host, Value::I64(-1)]),
            ),
            (
                "net_recv",
                net_recv_fn(&mut heaps, &mut out, &[Value::I64(0), Value::I64(0)]),
            ),
        ] {
            let Ok(NativeResult::Tag {
                tag,
                payload: Value::Ref(message),
            }) = answer
            else {
                panic!("{op}'s guard answers the failure span")
            };
            assert_eq!(tag, PLATFORM_NET_OTHER, "{op}'s guard floors");
            let message = heaps.str_at(message).expect("the message reads");
            assert!(
                message.starts_with(&format!("{op} ")),
                "{op}'s message names the op: {message}"
            );
        }
    }

    /// The read bound's guard agrees across the two faces: a
    /// non-positive `max_bytes` answers the process face's io floor and
    /// the net face's net floor, never a class naming a remote event.
    #[test]
    fn the_non_positive_read_bound_floors_on_both_faces() {
        let mut objects = Objects::new(FIBER_ROOT);
        let mut fibers: Vec<crate::fiber::Fiber> = Vec::new();
        let mut claims: Vec<crate::claims::ClaimTable> = vec![crate::claims::ClaimTable::default()];
        let mut heaps = Heaps::new(FIBER_ROOT, &mut objects, &mut fibers, &mut claims, true);
        let mut out = OutputSink::captured();
        let tag = |answer: Result<NativeResult, Trap>| match answer {
            Ok(NativeResult::Tag { tag, .. }) => tag,
            other => panic!("the guard answers the failure span: {other:?}"),
        };
        assert_eq!(
            tag(net_recv_fn(&mut heaps, &mut out, &[
                Value::I64(0),
                Value::I64(-5)
            ])),
            PLATFORM_NET_OTHER,
            "the net read bound floors on the net family"
        );
        assert_eq!(
            tag(crate::proc::proc_read_fn(&mut heaps, &mut out, &[
                Value::I64(0),
                Value::I64(0)
            ])),
            crate::native::PLATFORM_IO_OTHER,
            "the process read bound floors on the io family"
        );
    }

    /// A wrong-typed argument names its own slot: the trap cites the
    /// offending index's word kind (never another argument's), and a
    /// missing argument answers the trap instead of indexing out of
    /// bounds. No case reaches a socket.
    #[test]
    fn type_mismatches_name_the_offending_slot() {
        let mut objects = Objects::new(FIBER_ROOT);
        let mut fibers: Vec<crate::fiber::Fiber> = Vec::new();
        let mut claims: Vec<crate::claims::ClaimTable> = vec![crate::claims::ClaimTable::default()];
        let mut heaps = Heaps::new(FIBER_ROOT, &mut objects, &mut fibers, &mut claims, true);
        let mut out = OutputSink::captured();
        // net_connect(host, port): the port word is wrong, not the host's
        let host = heaps.current().intern("example.invalid");
        assert_eq!(
            net_connect_fn(&mut heaps, &mut out, &[
                Value::Ref(RefId::new(FIBER_ROOT, host)),
                Value::Bool(true)
            ]),
            Err(Trap::SlotTypeMismatch {
                slot: 1,
                expected: SlotType::I64,
                actual: SlotType::Bool,
            })
        );
        // net_send(conn, data): the data word is wrong, and a missing one
        // answers the same trap instead of panicking on args[1]
        for args in [vec![Value::I64(0), Value::I64(7)], vec![Value::I64(0)]] {
            assert_eq!(
                net_send_fn(&mut heaps, &mut out, &args),
                Err(Trap::SlotTypeMismatch {
                    slot: 1,
                    expected: SlotType::Ref,
                    actual: SlotType::I64,
                })
            );
        }
        // http_get(url): the single argument names itself
        assert_eq!(
            http_get_fn(&mut heaps, &mut out, &[Value::I64(1)]),
            Err(Trap::SlotTypeMismatch {
                slot: 0,
                expected: SlotType::Ref,
                actual: SlotType::I64,
            })
        );
        // net_accept(lid) and net_listen(host, port) name their own slots
        // the same way
        assert_eq!(
            net_accept_fn(&mut heaps, &mut out, &[Value::Ref(RefId::new(
                FIBER_ROOT, host
            ))]),
            Err(Trap::SlotTypeMismatch {
                slot: 0,
                expected: SlotType::I64,
                actual: SlotType::Ref,
            })
        );
        assert_eq!(
            net_listen_fn(&mut heaps, &mut out, &[Value::I64(1), Value::I64(80)]),
            Err(Trap::SlotTypeMismatch {
                slot: 0,
                expected: SlotType::Ref,
                actual: SlotType::I64,
            })
        );
    }

    /// The parked connect's raw machine: a
    /// loopback connect either completes at once or stands in progress
    /// with the wake's SO_ERROR probe finishing it — the registered
    /// handle live either way — and a refused port answers its class
    /// without any park surviving. The retry loop is the test's own
    /// poll: an in-progress connect on loopback completes in
    /// milliseconds, and the machine's own caller (the reactor) polls
    /// the same way.
    #[test]
    #[cfg(target_os = "linux")]
    fn the_raw_connect_machine_registers_through_either_door() {
        let mut conns = Connections::default();
        conns.enable_parking();
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback bind");
        let addr = listener.local_addr().expect("local address");
        let conn = match conns.start_connect(&addr.ip().to_string(), addr.port()) {
            NetConnectStart::Done(Ok(conn)) => conn,
            NetConnectStart::Pending(conn) => {
                let mut answered = None;
                for _ in 0..500 {
                    match conns.connect_wake(conn) {
                        ConnectWake::Pending { .. } => std::thread::sleep(Duration::from_millis(1)),
                        wake @ ConnectWake::Done(_) => {
                            answered = Some(wake);
                            break;
                        },
                    }
                }
                match answered.expect("the loopback connect completes") {
                    ConnectWake::Done(Ok(done)) => {
                        assert_eq!(done, conn, "the wake registers under the row's id");
                        conn
                    },
                    other => panic!("the parked wake answered wrong: {other:?}"),
                }
            },
            other @ NetConnectStart::Done(_) => {
                panic!("a live listener's connect: {other:?}")
            },
        };
        // the registered handle carries data: the accepted peer reads
        // what the machine's connection wrote
        let mut pending = b"ping".to_vec();
        match conns.try_send(conn, &mut pending) {
            NetAttempt::Done(Ok(())) => {},
            other => panic!("the fresh loopback buffer takes the ping: {other:?}"),
        }
        let (mut peer, _) = listener.accept().expect("the peer accepts");
        let mut got = [0; 4];
        peer.read_exact(&mut got).expect("the peer reads the ping");
        assert_eq!(&got, b"ping");
        conns.close(conn);
        conns.cancel_connect(conn);
        assert!(conns.raw_connect_handle(conn).is_none(), "the row is gone");

        // a refused port: the listener dropped, the machine answers the
        // refused class through whichever door the OS picks
        drop(peer);
        let port = addr.port();
        let mut refused = None;
        match conns.start_connect("127.0.0.1", port) {
            NetConnectStart::Done(Err(err)) => refused = Some(err),
            NetConnectStart::Pending(row) => {
                for _ in 0..500 {
                    match conns.connect_wake(row) {
                        ConnectWake::Pending { .. } => std::thread::sleep(Duration::from_millis(1)),
                        ConnectWake::Done(Err(err)) => {
                            refused = Some(err);
                            break;
                        },
                        ConnectWake::Done(Ok(conn)) => {
                            // a parallel test re-bound the port: not a
                            // refused probe, the live-listener leg above
                            // already covered that door
                            conns.close(conn);
                            break;
                        },
                    }
                }
            },
            NetConnectStart::Done(Ok(conn)) => conns.close(conn),
        }
        if let Some(err) = refused {
            assert_eq!(NetClass::of(&err), NetClass::Refused, "the class: {err}");
        }
    }

    /// The parked DNS twin's machine: a
    /// name answers the pre-minted pending row at once — the drive
    /// thread never blocks in the resolution — the eventfd the row's
    /// interest and its readability the stage's direction; the wake
    /// takes the helper's answer, starts the connect stage over the
    /// resolved addresses, and registers under the very id the parked
    /// caller saw. An IP literal keeps the inline path: no helper
    /// thread ever starts for it. The retry loops are the test's own
    /// poll, the reactor's discipline.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_resolving_connect_parks_on_the_helper_and_wakes_through_it() {
        let mut conns = Connections::default();
        conns.enable_parking();
        // a dual-stack loopback listener: "localhost" resolves to either
        // loopback family (in the resolver's own order), and both reach
        // the same bound socket, so whichever address the machine tries
        // first connects
        let listener = TcpListener::bind(SocketAddr::from((std::net::Ipv6Addr::UNSPECIFIED, 0)))
            .expect("the dual-stack loopback bind");
        let addr = listener.local_addr().expect("local address");
        let port = addr.port();
        // the literal keeps the inline path: the machine starts at its
        // connect stage, no resolver row, no helper thread (either door
        // of the landed machine's own — a loopback connect connects at
        // once or stands in progress)
        let literal = match conns.start_connect("127.0.0.1", port) {
            NetConnectStart::Done(Ok(conn)) => conn,
            NetConnectStart::Pending(row) => {
                let mut registered = None;
                for _ in 0..500 {
                    match conns.connect_wake(row) {
                        ConnectWake::Pending { .. } => std::thread::sleep(Duration::from_millis(1)),
                        ConnectWake::Done(Ok(conn)) => {
                            registered = Some(conn);
                            break;
                        },
                        ConnectWake::Done(Err(err)) => panic!("a live listener's literal: {err}"),
                    }
                }
                registered.expect("the loopback literal connect completes")
            },
            other @ NetConnectStart::Done(_) => panic!("a literal connect: {other:?}"),
        };
        assert!(
            conns.resolver.is_none(),
            "the inline literal path starts no helper thread"
        );
        conns.close(literal);
        // the name parks at its resolve stage: the row stands before
        // any answer, the eventfd the interest the wake reads
        let conn = match conns.start_connect("localhost", port) {
            NetConnectStart::Pending(conn) => conn,
            other @ NetConnectStart::Done(_) => panic!("a resolving name parks: {other:?}"),
        };
        assert!(conns.resolver.is_some(), "the helper thread stands");
        assert_eq!(
            conns.connect_interest(conn),
            crate::reactor::Direction::Read,
            "the resolve stage watches the eventfd's readability"
        );
        assert!(
            conns.raw_connect_handle(conn).is_some(),
            "the posted eventfd is the registration key"
        );
        let mut registered = None;
        for _ in 0..1000 {
            match conns.connect_wake(conn) {
                ConnectWake::Pending { .. } => std::thread::sleep(Duration::from_millis(1)),
                ConnectWake::Done(Ok(done)) => {
                    registered = Some(done);
                    break;
                },
                ConnectWake::Done(Err(err)) => panic!("localhost resolves: {err}"),
            }
        }
        assert_eq!(registered.expect("the resolved connect lands"), conn);
        // the registered handle carries data: the accepted peer reads
        // what the machine's connection wrote
        let mut pending = b"ping".to_vec();
        match conns.try_send(conn, &mut pending) {
            NetAttempt::Done(Ok(())) => {},
            other => panic!("the fresh loopback buffer takes the ping: {other:?}"),
        }
        // the literal's already closed connection sits first in the
        // backlog, so the accepts drain to the live one
        // deterministically
        let mut got = [0; 4];
        let peer = loop {
            let (mut sock, _) = listener.accept().expect("the peer accepts");
            // the closed literal's stale backlog entry answers EOF
            // and drains; the live connection reads the ping
            if sock.read_exact(&mut got).is_ok_and(|()| &got == b"ping") {
                break sock;
            }
        };
        assert_eq!(&got, b"ping");
        drop(peer);
        // a canceled resolve row releases clean: the helper's late
        // posting lands on a dropped row and a live fd, the interest
        // the cancel already deregistered elsewhere
        let canceled = match conns.start_connect("localhost", port) {
            NetConnectStart::Pending(conn) => conn,
            other @ NetConnectStart::Done(_) => {
                panic!("a second resolving name parks: {other:?}")
            },
        };
        conns.cancel_connect(canceled);
        assert!(
            conns.raw_connect_handle(canceled).is_none(),
            "the canceled row is gone"
        );
        match conns.connect_wake(canceled) {
            ConnectWake::Done(Err(err)) => {
                assert_eq!(
                    err.to_string(),
                    format!("unknown connection {canceled}"),
                    "a canceled row answers the unknown-handle floor"
                );
            },
            other => panic!("the canceled row answered: {other:?}"),
        }
        // the drop joins the helper: a leaked worker would hang it
        drop(conns);
    }

    /// A failed resolution answers its own error (NXDOMAIN, no
    /// addresses): the helper posts the lookup's failure, the wake
    /// answering the `net_other` floor the class mapping reads. The
    /// bounded poll answers an environment whose lookup stalls past
    /// the bound loudly, never hanging the drive.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_failed_resolution_answers_its_own_error() {
        let mut conns = Connections::default();
        conns.enable_parking();
        let conn = match conns.start_connect("example.invalid", 80) {
            NetConnectStart::Pending(conn) => conn,
            other @ NetConnectStart::Done(_) => panic!("an unresolvable name parks: {other:?}"),
        };
        let mut failed = None;
        for _ in 0..1000 {
            match conns.connect_wake(conn) {
                ConnectWake::Pending { .. } => std::thread::sleep(Duration::from_millis(10)),
                ConnectWake::Done(Err(err)) => {
                    failed = Some(err);
                    break;
                },
                ConnectWake::Done(Ok(conn)) => {
                    panic!("example.invalid resolves nowhere: {conn}")
                },
            }
        }
        let err = failed.expect("the lookup fails");
        assert_eq!(NetClass::of(&err), NetClass::Other, "the class: {err}");
        assert_eq!(
            conns.connect_interest(conn),
            crate::reactor::Direction::Write,
            "the failed row is gone, the connect's own direction the default"
        );
    }

    /// The local-address op: a port-0 bind reports its bound address
    /// ("host:port", a real port), and the unknown handle answers the
    /// inert empty string (the total seam's answer).
    #[test]
    fn the_listener_reports_its_local_address() {
        let mut listeners = Listeners::default();
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback bind");
        let bound = listener.local_addr().expect("local address");
        let lid = listeners.register(listener);
        let addr = listeners.local_addr(lid);
        let port = addr.rsplit(':').next().unwrap_or_default();
        assert_eq!(
            port.parse::<u16>().expect("the rendered port"),
            bound.port(),
            "the port-0 bind reports its bound port: {addr}"
        );
        assert!(addr.starts_with("127.0.0.1:"), "the rendering: {addr}");
        assert_eq!(listeners.local_addr(9), "", "the unknown handle is inert");
    }

    /// The server half's spans: a port out of range answers the refused
    /// class before any socket opens, a bind against a held port answers
    /// the addr_in_use class, and an unknown listener is the same floor
    /// every unknown handle is (the close of one the idempotent no-op).
    #[test]
    fn the_listener_table_names_its_classes() {
        let mut objects = Objects::new(FIBER_ROOT);
        let mut fibers: Vec<crate::fiber::Fiber> = Vec::new();
        let mut claims: Vec<crate::claims::ClaimTable> = vec![crate::claims::ClaimTable::default()];
        let mut heaps = Heaps::new(FIBER_ROOT, &mut objects, &mut fibers, &mut claims, true);
        let mut out = OutputSink::captured();
        let host = heaps.current().intern("127.0.0.1");
        let held = TcpListener::bind("127.0.0.1:0").expect("the held probe");
        let port = held.local_addr().expect("bound address").port();
        let listen_tag =
            |heaps: &mut Heaps, out: &mut OutputSink, port: i64| match net_listen_fn(heaps, out, &[
                Value::Ref(RefId::new(FIBER_ROOT, host)),
                Value::I64(port),
            ]) {
                Ok(NativeResult::Tag { tag, .. }) => tag,
                other => panic!("the listen answered no span: {other:?}"),
            };
        assert_eq!(
            listen_tag(&mut heaps, &mut out, 65536),
            PLATFORM_NET_OTHER,
            "a port out of range names the net floor"
        );
        assert_eq!(
            listen_tag(&mut heaps, &mut out, i64::from(port)),
            PLATFORM_NET_ADDR_IN_USE,
            "a held port names the addr_in_use class"
        );
        let mut listeners = Listeners::default();
        match listeners.try_accept(7) {
            NetAttempt::Done(Err(err)) => {
                assert_eq!(err.to_string(), "unknown listener 7");
                assert_eq!(NetClass::of(&err), NetClass::Other);
            },
            other => panic!("an unknown handle answers its own error: {other:?}"),
        }
        listeners.close(7);
    }

    /// The response's decode: the status line's code, the header
    /// section lowercased per name with a repeat keeping its last
    /// value, a Content-Length truncating the body to its count.
    #[test]
    fn the_response_parses_status_headers_and_body() {
        let seen = b"HTTP/1.0 404 Not Found\r\nContent-Type: text/plain\r\n\r\nmissed";
        let resp = parse_response(seen).expect("the response parses");
        assert_eq!(resp.status, 404);
        assert_eq!(resp.headers, vec![(
            "content-type".to_owned(),
            "text/plain".to_owned()
        )]);
        assert_eq!(resp.body, "missed");

        let repeated = b"HTTP/1.0 200 OK\r\nSet-Cookie: a\r\nSet-Cookie: b\r\n\r\n";
        let resp = parse_response(repeated).expect("the repeated header parses");
        assert_eq!(resp.headers, vec![
            ("set-cookie".to_owned(), "a".to_owned()),
            ("set-cookie".to_owned(), "b".to_owned())
        ]);

        let framed = b"HTTP/1.0 200 OK\r\nContent-Length: 5\r\n\r\nkept-out";
        let resp = parse_response(framed).expect("the framed response parses");
        assert_eq!(resp.body, "kept-", "the length truncates the close tail");
    }

    /// The decode's refusals: no header terminator, a status line that
    /// does not parse, a garbage Content-Length, a non-UTF-8 body —
    /// every one the `net_other` floor's message.
    #[test]
    fn the_response_refuses_malformed_shapes() {
        let missing = parse_response(b"HTTP/1.0 200 OK\r\nno terminator");
        assert_eq!(
            missing.expect_err("no terminator refuses").to_string(),
            "malformed response: no header terminator"
        );
        let status = parse_response(b"HTTP/1.0 not-a-code\r\n\r\n");
        assert_eq!(
            status.expect_err("a garbage status refuses").to_string(),
            "malformed response: status line \"HTTP/1.0 not-a-code\""
        );
        let framed = parse_response(b"HTTP/1.0 200 OK\r\nContent-Length: wide\r\n\r\n");
        assert_eq!(
            framed.expect_err("a garbage length refuses").to_string(),
            "malformed response: Content-Length"
        );
        let binary = parse_response(b"HTTP/1.0 200 OK\r\n\r\n\xff\xfe");
        assert_eq!(
            binary.expect_err("a non-UTF-8 body refuses").to_string(),
            "invalid UTF-8 in the response body"
        );
        // a folded continuation line carries no field name: the section reads
        // whole lines alone, so the obsolete form refuses
        let folded = parse_response(b"HTTP/1.0 200 OK\r\nX-Long: one\r\n  two\r\n\r\n");
        assert_eq!(
            folded.expect_err("a folded header refuses").to_string(),
            "malformed response: header line \"  two\""
        );
    }

    /// The status line names an `HTTP/1.x` answer: another protocol's bytes
    /// (a plaintext port's TLS alert, a peer's greeting) carry a numeric
    /// second token too, so the version is what tells a response apart.
    #[test]
    fn a_non_http_answer_refuses_its_status_line() {
        let greeting = parse_response(b"HELLO 200 OK\r\n\r\nbody");
        assert_eq!(
            greeting.expect_err("a greeting is no response").to_string(),
            "malformed response: status line \"HELLO 200 OK\""
        );
        // a TLS record's warning alert answering the plaintext GET
        let alert = parse_response(&[0x15, 0x03, 0x01, 0x00, 0x02, 0x02, 0x0a]);
        assert_eq!(
            alert.expect_err("a TLS alert is no response").to_string(),
            "malformed response: no header terminator"
        );
        // a server answering HTTP/1.1 parses like a 1.0 one
        let resp = parse_response(b"HTTP/1.1 200 OK\r\n\r\nbody").expect("1.1 parses");
        assert_eq!((resp.status, resp.body.as_str()), (200, "body"));
    }

    /// An interim `1xx` answer precedes the final one and carries no body, so
    /// the parse restarts past it; the protocol switch ends the exchange.
    #[test]
    fn an_interim_answer_precedes_the_final_one() {
        let interim =
            b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nbody";
        let resp = parse_response(interim).expect("the final answer parses");
        assert_eq!((resp.status, resp.body.as_str()), (200, "body"));
        let chained = b"HTTP/1.1 103 Early Hints\r\nLink: </a.css>\r\n\r\nHTTP/1.0 404 Not Found\r\n\r\nmissed";
        let resp = parse_response(chained).expect("two interims parse");
        assert_eq!((resp.status, resp.body.as_str()), (404, "missed"));
        let lone = parse_response(b"HTTP/1.1 100 Continue\r\n\r\n");
        assert_eq!(
            lone.expect_err("a lone interim is no answer").to_string(),
            "malformed response: no header terminator"
        );
        let switched = parse_response(b"HTTP/1.1 101 Switching Protocols\r\n\r\n");
        assert_eq!(
            switched
                .expect_err("no upgrade request was sent")
                .to_string(),
            "malformed response: 101 Switching Protocols answers no upgrade request"
        );
    }

    /// The body's framing: the chunked coding decodes — the size lines
    /// (extensions dropped), the terminating zero chunk, the trailers
    /// behind it dropped, an announced length standing down to the
    /// framing — while a coding this tier does not decode refuses naming
    /// itself instead of handing its framing out as the body, and the
    /// rows that announce a length must agree.
    #[test]
    fn the_chunked_body_decodes_and_undecodable_codings_refuse() {
        let chunked =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n";
        let resp = parse_response(chunked).expect("the chunk framing decodes");
        assert_eq!(resp.body, "hello");
        // extensions drop, sizes read case-insensitively, chunks stack, and
        // the zero chunk's trailer section stays out of the parsed headers
        let loaded = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n\
            a\r\n0123456789\r\n3;x=y\r\nxyz\r\n0\r\nX-Trailer: kept-out\r\n\r\n";
        let resp = parse_response(loaded).expect("the framed chunks decode");
        assert_eq!(resp.body, "0123456789xyz");
        assert!(resp.headers.iter().all(|(name, _)| name != "x-trailer"));
        // the framing takes the body's extent over an announced length: the
        // count stands down even when it cannot parse
        let over_len = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: wide\
            \r\n\r\n5\r\nhello\r\n0\r\n\r\n";
        assert_eq!(
            parse_response(over_len)
                .expect("the coding takes the extent over the length")
                .body,
            "hello"
        );
        let stacked =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip, chunked\r\nContent-Length: 4\r\n\r\nbody";
        assert_eq!(
            parse_response(stacked)
                .expect_err("the gzip leg still refuses")
                .to_string(),
            "undecoded transfer coding gzip"
        );
        let misordered = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked, gzip\r\n\r\n0\r\n\r\n";
        assert_eq!(
            parse_response(misordered)
                .expect_err("the chunked coding must end the list")
                .to_string(),
            "undecoded transfer coding chunked, gzip"
        );
        let identity = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: identity\r\n\r\nbody";
        assert_eq!(
            parse_response(identity)
                .expect("identity is no coding")
                .body,
            "body"
        );
        // names are case-insensitive: the bound and the coding read lowercased
        let upper = b"HTTP/1.0 200 OK\r\nCONTENT-LENGTH: 5\r\n\r\nkept-out";
        assert_eq!(
            parse_response(upper)
                .expect("an uppercased name bounds too")
                .body,
            "kept-"
        );
        let upper_coded = b"HTTP/1.0 200 OK\r\nTRANSFER-ENCODING: Chunked\r\n\r\n0\r\n\r\n";
        assert_eq!(
            parse_response(upper_coded)
                .expect("an uppercased coding decodes too")
                .body,
            ""
        );
        let agreed = b"HTTP/1.0 200 OK\r\nContent-Length: 5\r\nContent-Length: 5\r\n\r\nkept-out";
        assert_eq!(
            parse_response(agreed)
                .expect("agreeing duplicates parse")
                .body,
            "kept-"
        );
        let conflicting =
            b"HTTP/1.0 200 OK\r\nContent-Length: 5\r\nContent-Length: 6\r\n\r\nhello!";
        assert_eq!(
            parse_response(conflicting)
                .expect_err("a split body extent refuses")
                .to_string(),
            "conflicting Content-Length 5 and 6"
        );
    }

    /// The chunked framing's own failures: a size line that is not hex
    /// refuses malformed, a chunk whose data or closing CRLF the received
    /// bytes do not reach is the short read, and a cut trailer section is
    /// one too.
    #[test]
    fn the_chunked_framing_refuses_its_cuts_and_garbage() {
        let garbage = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n0\r\n\r\n";
        let err = parse_response(garbage).expect_err("a size line is hex or nothing");
        assert_eq!(err.to_string(), "malformed response: chunk size line");
        assert_eq!(
            NetClass::of(&err),
            NetClass::Other,
            "a malformed body folds into the floor"
        );
        let garbled =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabcX\r\n0\r\n\r\n";
        assert_eq!(
            parse_response(garbled)
                .expect_err("the chunk's closing CRLF is framing")
                .to_string(),
            "malformed response: chunk framing"
        );
        let cut = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhel";
        let err = parse_response(cut).expect_err("an announced chunk short read refuses");
        assert_eq!(
            err.to_string(),
            "chunked body truncated: announced 5 chunk bytes, saw 3"
        );
        assert_eq!(
            err.kind(),
            ErrorKind::UnexpectedEof,
            "a cut body is the short read"
        );
        let cut_line = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5";
        assert_eq!(
            parse_response(cut_line)
                .expect_err("the size line's own cut refuses")
                .to_string(),
            "chunked body truncated: the chunk size line"
        );
        let cut_trailers =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n0\r\nX-Trailer: t";
        assert_eq!(
            parse_response(cut_trailers)
                .expect_err("a trailer section without its end refuses")
                .to_string(),
            "chunked body truncated: the trailer section"
        );
    }

    /// The 1 MiB cap reads the decoded body bytes alone: the framing
    /// overhead is free of it, a chunk carrying the decoded total past it
    /// refuses, and an announced length past it refuses before its short
    /// read names the absurd count.
    #[test]
    fn the_cap_reads_the_decoded_body_alone() {
        let head = b"HTTP/1.0 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n";
        // the cap of decoded bytes in 16-byte chunks: the framing pushes the
        // raw response well past the cap, the decode still answers whole
        let mut framed = Vec::new();
        for _ in 0..(NET_CAP / 16) {
            framed.extend_from_slice(b"10\r\n0123456789abcdef\r\n");
        }
        framed.extend_from_slice(b"0\r\n\r\n");
        let mut raw = head.to_vec();
        raw.extend_from_slice(&framed);
        assert!(
            raw.len() > NET_CAP,
            "the framing leaves the raw response over the cap"
        );
        let resp = parse_response(&raw).expect("the framing overhead costs the cap nothing");
        assert_eq!(resp.body.len(), NET_CAP);
        // one more chunk takes the decoded total past the cap
        let mut over = head.to_vec();
        over.extend_from_slice(b"1\r\nx\r\n");
        over.extend_from_slice(&framed);
        let err = parse_response(&over).expect_err("the decoded total is the cap's subject");
        assert_eq!(err.to_string(), "response exceeds the 1 MiB cap");
        let announced = b"HTTP/1.0 200 OK\r\nContent-Length: 2097152\r\n\r\na few bytes";
        assert_eq!(
            parse_response(announced)
                .expect_err("an announced length past the cap refuses")
                .to_string(),
            "response exceeds the 1 MiB cap"
        );
    }

    /// The exchange's raw read bound stops the reads: a stream whose
    /// received bytes pass it answers the refusal without the buffer
    /// growing further — the decode-side cap's memory guard.
    #[test]
    fn the_raw_read_bound_stops_the_exchange() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback bind");
        let addr = listener.local_addr().expect("local address");
        let server = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().expect("the exchange connects");
            let mut request = [0; 18];
            sock.read_exact(&mut request)
                .expect("the server reads the request");
            assert_eq!(&request, b"GET / HTTP/1.0\r\n\r\n");
            sock.write_all(b"HTTP/1.0 200 OK\r\n\r\n")
                .expect("the server sends its head");
            let body = vec![b'x'; HTTP_RAW_BOUND - 16];
            sock.write_all(&body).expect("the server sends its body");
            sock.write_all(b"xxx")
                .expect("the server finishes the stream");
        });
        let mut client = TcpStream::connect(addr).expect("loopback connect");
        assert_eq!(
            exchange(&mut client, "GET / HTTP/1.0\r\n\r\n", NET_TIMEOUT)
                .expect_err("the raw bound refuses")
                .to_string(),
            "response exceeds the 1 MiB cap"
        );
        server.join().expect("the server thread ends");
    }

    /// The decode over a loopback socket: the interim answer a server sends
    /// ahead of its final one costs the caller nothing, and a chunked
    /// answer's framing decodes away.
    #[test]
    fn the_loopback_exchange_parses_past_an_interim_answer() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback bind");
        let addr = listener.local_addr().expect("local address");
        let server = std::thread::spawn(move || {
            for response in [
                &b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.0 200 OK\r\nContent-Length: 4\r\n\r\nbody"[..],
                &b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n"[..],
            ] {
                let (mut sock, _) = listener.accept().expect("the exchange connects");
                let mut request = [0; 18];
                sock.read_exact(&mut request)
                    .expect("the server reads the request");
                assert_eq!(&request, b"GET / HTTP/1.0\r\n\r\n");
                sock.write_all(response)
                    .expect("the server sends its response");
            }
        });
        let mut interim = TcpStream::connect(addr).expect("loopback connect");
        let resp = exchange(&mut interim, "GET / HTTP/1.0\r\n\r\n", NET_TIMEOUT)
            .expect("the final answer parses");
        assert_eq!((resp.status, resp.body.as_str()), (200, "body"));
        let mut chunked = TcpStream::connect(addr).expect("loopback connect");
        let resp = exchange(&mut chunked, "GET / HTTP/1.0\r\n\r\n", NET_TIMEOUT)
            .expect("the chunked answer decodes");
        assert_eq!(resp.body, "hello");
        server.join().expect("the server thread ends");
    }

    /// The success answer: the response record's three words under the ok
    /// discriminant, the header map's rows readable back by name — a repeated
    /// name crossing as its last value, the recorded loss.
    #[test]
    fn the_answer_spans_the_response_record() {
        let mut objects = Objects::new(FIBER_ROOT);
        let mut fibers: Vec<crate::fiber::Fiber> = Vec::new();
        let mut claims: Vec<crate::claims::ClaimTable> = vec![crate::claims::ClaimTable::default()];
        let mut heaps = Heaps::new(FIBER_ROOT, &mut objects, &mut fibers, &mut claims, true);
        let resp = HttpResponse {
            status: 201,
            headers: vec![
                ("server".to_owned(), "probe".to_owned()),
                ("set-cookie".to_owned(), "a".to_owned()),
                ("set-cookie".to_owned(), "b".to_owned()),
            ],
            body: "made".to_owned(),
        };
        let answer = resp_answer(&mut heaps, resp);
        let NativeResult::Span { tag, payload } = answer else {
            panic!("the answer is the span channel: {answer:?}");
        };
        assert_eq!(tag, PLATFORM_IO_OK);
        assert_eq!(payload.len(), 3);
        assert_eq!(payload[0], Value::I64(201));
        let Value::Ref(map) = payload[1] else {
            panic!("word 1 is the header map");
        };
        let name = heaps.new_str("server".to_owned());
        let hit = heaps.map_at(map, name).expect("the map reads");
        let Some(MapHit::One(Value::Ref(word))) = hit else {
            panic!("the row stores the value word: {hit:?}");
        };
        let value = heaps.str_at(word).expect("the value reads").to_owned();
        assert_eq!(value, "probe");
        let cookie = heaps.new_str("set-cookie".to_owned());
        let Some(MapHit::One(Value::Ref(word))) =
            heaps.map_at(map, cookie).expect("the repeated name reads")
        else {
            panic!("the repeated name collapses to one row");
        };
        assert_eq!(
            heaps.str_at(word).expect("the last value reads"),
            "b",
            "a repeated name keeps its last value"
        );
        let Value::Ref(body) = payload[2] else {
            panic!("word 2 is the body string");
        };
        assert_eq!(heaps.str_at(body).expect("the body reads"), "made");
    }

    /// The recv's answer shapes: the raw face hands the bytes out as
    /// they arrived, and the string face answers an invalid-UTF-8
    /// payload the taxonomy's own `utf8_err` tag, never a net class.
    #[test]
    fn the_recv_faces_answer_their_own_shapes() {
        let mut objects = Objects::new(FIBER_ROOT);
        let mut fibers: Vec<crate::fiber::Fiber> = Vec::new();
        let mut claims: Vec<crate::claims::ClaimTable> = vec![crate::claims::ClaimTable::default()];
        let mut heaps = Heaps::new(FIBER_ROOT, &mut objects, &mut fibers, &mut claims, true);
        let binary = recv_answer(&mut heaps, true, vec![0xff, 0xfe, 0x00]);
        let NativeResult::Tag { tag, payload } = binary else {
            panic!("the raw answer is a span: {binary:?}");
        };
        assert_eq!(tag, PLATFORM_IO_OK);
        let Value::Ref(bytes) = payload else {
            panic!("the raw answer carries the bytes word: {payload:?}");
        };
        assert_eq!(heaps.bytes_at(bytes).expect("the bytes read"), &[
            0xff, 0xfe, 0x00
        ]);
        let invalid = recv_answer(&mut heaps, false, vec![0xff, 0xfe]);
        let NativeResult::Tag { tag, .. } = invalid else {
            panic!("the string answer is a span: {invalid:?}");
        };
        assert_eq!(
            tag, PLATFORM_UTF8_ERR,
            "an invalid payload names the utf8_err class, never a net class"
        );
        let text = recv_answer(&mut heaps, false, b"hello".to_vec());
        let NativeResult::Tag {
            tag,
            payload: Value::Ref(word),
        } = text
        else {
            panic!("the string answer is a span: {text:?}");
        };
        assert_eq!(
            (tag, heaps.str_at(word).expect("the text reads")),
            (PLATFORM_IO_OK, "hello")
        );
    }

    /// The errno sides: a would-block and a host signal are the attempt
    /// standing, every other errno the failure it is — and a signal names no
    /// peer event, so no net class answers it.
    #[test]
    fn the_errno_sides_name_the_attempt() {
        assert_eq!(
            attempt_side(&io::Error::from(ErrorKind::WouldBlock)),
            AttemptSide::WouldBlock
        );
        assert_eq!(
            attempt_side(&io::Error::from(ErrorKind::Interrupted)),
            AttemptSide::Interrupted
        );
        assert_eq!(
            attempt_side(&io::Error::from(ErrorKind::ConnectionReset)),
            AttemptSide::Failed
        );
        assert!(AttemptSide::WouldBlock.stands());
        assert!(AttemptSide::Interrupted.stands());
        assert!(!AttemptSide::Failed.stands());
        assert_eq!(
            NetClass::of(&io::Error::from(ErrorKind::Interrupted)),
            NetClass::Other,
            "a host signal is never rendered as a class"
        );
    }

    /// The connect probe's errno sides: the socket's own state names the
    /// attempt, and a host signal keeps it pending rather than refusing a
    /// connection the kernel still completes.
    #[test]
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn the_connect_errno_sides_name_the_attempt() {
        use raw::raw_sock::{ConnectState, EALREADY, EINPROGRESS, EISCONN, connect_state};
        let side = |errno: i32| connect_state(&io::Error::from_raw_os_error(errno));
        assert_eq!(side(EISCONN), ConnectState::Connected);
        assert_eq!(side(EINPROGRESS), ConnectState::Pending);
        assert_eq!(side(EALREADY), ConnectState::Pending);
        assert_eq!(
            connect_state(&io::Error::from(ErrorKind::Interrupted)),
            ConnectState::Pending,
            "a signal interrupted the call, not the attempt"
        );
        assert_eq!(
            connect_state(&io::Error::from(ErrorKind::ConnectionRefused)),
            ConnectState::Failed
        );
    }

    /// A host signal is not the accept's answer on either door: the parked twin
    /// re-arms its wait and the blocking twin polls again, and the connection
    /// the kernel queued lands on the retry — never a failure span, never a
    /// lost socket. The lever synthesizes the errno; no signal is delivered.
    #[test]
    fn an_interrupted_accept_keeps_the_queued_connection() {
        let mut listeners = Listeners::default();
        listeners.enable_parking();
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback bind");
        let addr = listener.local_addr().expect("local address");
        let lid = listeners.register(listener);
        let _client = TcpStream::connect(addr).expect("the backlog takes the connect");
        inject_interrupts(1);
        match listeners.try_accept(lid) {
            NetAttempt::Park => {},
            other @ NetAttempt::Done(_) => {
                panic!("a signal on the parked accept stands the wait: {other:?}")
            },
        }
        match listeners.try_accept(lid) {
            NetAttempt::Done(Ok(_accepted)) => {},
            other @ (NetAttempt::Park | NetAttempt::Done(Err(_))) => {
                panic!("the queued connection lands on the retry: {other:?}")
            },
        }
        // the blocking twin: the signal cut the accept, the next round takes
        // the queued connection
        let mut blocked = Listeners::default();
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback bind");
        let addr = listener.local_addr().expect("local address");
        let lid = blocked.register(listener);
        let _client = TcpStream::connect(addr).expect("the backlog takes the connect");
        inject_interrupts(1);
        let accepted = blocked
            .accept(lid)
            .expect("the retry accepts the queued connection");
        assert!(accepted.peer_addr().is_ok(), "the accepted socket stands");
    }

    /// A host signal is not the data attempt's answer either: the parked write
    /// keeps its whole payload (the signal moved no bytes) and the parked read
    /// re-arms, while the blocking read retries and takes the bytes the signal
    /// never consumed.
    #[test]
    fn an_interrupted_data_attempt_keeps_the_wait_standing() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback bind");
        let addr = listener.local_addr().expect("local address");
        let mut client = TcpStream::connect(addr).expect("the backlog takes the connect");
        let (server, _) = listener.accept().expect("the peer accepts");
        let mut conns = Connections::default();
        conns.enable_parking();
        let conn = conns.register(server);
        let mut pending = b"ping".to_vec();
        inject_interrupts(1);
        match conns.try_send(conn, &mut pending) {
            NetAttempt::Park => {},
            other @ NetAttempt::Done(_) => {
                panic!("a signal on the parked send stands the wait: {other:?}")
            },
        }
        assert_eq!(pending, b"ping", "the signal sent no bytes");
        match conns.try_send(conn, &mut pending) {
            NetAttempt::Done(Ok(())) => {},
            other @ (NetAttempt::Park | NetAttempt::Done(Err(_))) => {
                panic!("the retry sends the payload: {other:?}")
            },
        }
        assert!(pending.is_empty(), "the retry drains the payload");
        let mut got = [0; 4];
        client
            .read_exact(&mut got)
            .expect("the peer reads the one payload");
        assert_eq!(&got, b"ping");
        inject_interrupts(1);
        match conns.try_recv(conn, 16) {
            NetAttempt::Park => {},
            other @ NetAttempt::Done(_) => {
                panic!("a signal on the parked read stands the wait: {other:?}")
            },
        }
        // the blocking twin retries the read and takes the bytes
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback bind");
        let addr = listener.local_addr().expect("local address");
        let mut client = TcpStream::connect(addr).expect("the backlog takes the connect");
        let (server, _) = listener.accept().expect("the peer accepts");
        let mut blocked = Connections::default();
        let server = blocked.bounded(server).expect("the configured timeouts");
        let conn = blocked.register(server);
        client.write_all(b"pong").expect("the peer writes");
        inject_interrupts(1);
        assert_eq!(
            blocked.recv(conn, 16).expect("the retry reads"),
            b"pong",
            "the signal consumed nothing"
        );
    }

    /// A signal inside the blocking exchange's read retries the read: the
    /// response the server sends still parses.
    #[test]
    fn an_interrupted_exchange_read_retries() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback bind");
        let addr = listener.local_addr().expect("local address");
        let server = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().expect("the exchange connects");
            // the request drains first: a close with it unread answers the
            // peer's read a reset instead of the response
            let mut request = [0; 18];
            sock.read_exact(&mut request)
                .expect("the server reads the request");
            assert_eq!(&request, b"GET / HTTP/1.0\r\n\r\n");
            sock.write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 4\r\n\r\nbody")
                .expect("the server sends its response");
        });
        let mut client = TcpStream::connect(addr).expect("loopback connect");
        inject_interrupts(1);
        let resp = exchange(&mut client, "GET / HTTP/1.0\r\n\r\n", NET_TIMEOUT)
            .expect("the retried read takes the response");
        server.join().expect("the server thread ends");
        assert_eq!(resp.body, "body");
    }

    /// The staged connect's row across a signal: the start's refusal would
    /// abandon the socket it opened, and the probe's would close a connection
    /// the kernel is still completing — both keep the row and let the next
    /// probe read it.
    #[test]
    #[cfg(target_os = "linux")]
    fn the_connect_row_stands_across_a_signal() {
        let mut conns = Connections::default();
        conns.enable_parking();
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback bind");
        let addr = listener.local_addr().expect("local address");
        inject_interrupts(1);
        let row = match conns.start_connect(&addr.ip().to_string(), addr.port()) {
            NetConnectStart::Pending(row) => row,
            other @ NetConnectStart::Done(_) => {
                panic!("a signal on the start stands the attempt: {other:?}")
            },
        };
        assert!(
            conns.raw_connect_handle(row).is_some(),
            "the attempt's socket stays with the row"
        );
        inject_interrupts(1);
        match conns.connect_wake(row) {
            ConnectWake::Pending { watch } => {
                assert_eq!(watch, crate::reactor::Direction::Write);
            },
            other @ ConnectWake::Done(_) => {
                panic!("a signal on the probe keeps the row: {other:?}")
            },
        }
        assert!(
            conns.raw_connect_handle(row).is_some(),
            "the probe did not abandon the connecting socket"
        );
        // the next probe reads the live attempt (the test's own bounded poll)
        let mut answered = None;
        for _ in 0..500 {
            match conns.connect_wake(row) {
                ConnectWake::Pending { .. } => std::thread::sleep(Duration::from_millis(1)),
                wake @ ConnectWake::Done(_) => {
                    answered = Some(wake);
                    break;
                },
            }
        }
        match answered.expect("the loopback connect completes") {
            ConnectWake::Done(Ok(registered)) => assert_eq!(registered, row),
            other => panic!("the connect answers its own row: {other:?}"),
        }
        conns.close(row);
        drop(listener);
    }
}
