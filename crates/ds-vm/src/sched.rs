//! The IO scheduler's data: the wait
//! table, the deadline wheel, and the FIFO run queue. A fiber parking
//! on a world op records what it waits for (an IO readiness interest
//! plus a bounded deadline — the net face's own wait bound — or the
//! timer-only wait, the time face's sleep op riding the same wheel);
//! the wake completes the parked op against the fiber's own store and
//! stages the answer for delivery at the resume point, the fiber
//! entering the run queue in wake order (FIFO fairness — the pure
//! fork-join drive's spawn-order determinism is unspecified once a
//! sibling can park on a world op). Cancellation
//! deregisters the interest first: the reactor never reports into a
//! fiber the cancel discipline already cut.
//!
//! The switching mechanics stay in the dispatcher (`crate::vm`); this
//! module is the representation and the pure queries over it.

use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, VecDeque},
    time::{Duration, Instant},
};

use crate::{
    fiber::FiberId,
    native::NativeResult,
    reactor::{Direction, IoHandle, TokenEvent},
    value::RefId,
    vm::Trap,
};

/// What one parked fiber waits for: the pending world op itself, in the
/// shape its completion needs. Every wait carries its own deadline —
/// the bounded-wait discipline the blocking natives always had
/// (`crate::net`'s configured timeout), restated as the parked twin —
/// so the deadline wheel, not a blocked thread, draws the line.
#[derive(Clone, Debug, PartialEq)]
pub enum WorldWait {
    /// `net_recv(conn, max)` / `net_recv_raw(conn, max)`: the readable
    /// wake performs the read (one read, at most `max` bytes) and
    /// answers the string span or, `raw`, the bytes as they arrived;
    /// the empty answer is the orderly close. `bound` carries the
    /// source-supplied deadline member's own span (`None` the
    /// configured wait bound), the wheel's firing and the timeout
    /// span's rendering both reading it.
    Recv {
        conn: i64,
        max: usize,
        deadline: Instant,
        raw: bool,
        bound: Option<Duration>,
    },
    /// `net_send(conn, data)`: the writable wake writes as much of
    /// `data` as the buffer takes; a partial write re-waits on the
    /// remainder (level-triggered readiness, no re-arm needed), the
    /// full drain answering the unit span. `bound` is the deadline
    /// member's own span, `recv`'s reading.
    Send {
        conn: i64,
        data: Vec<u8>,
        deadline: Instant,
        bound: Option<Duration>,
    },
    /// `net_accept(lid)` / `net_accept_deadline(lid, nanos)`: the
    /// readable wake (a pending connection is readable) performs the
    /// accept and answers the accepted connection's handle, the stream
    /// registering into the connection table like a connecting one. The
    /// plain wait carries no deadline: the signal is the quiet accept's
    /// backstop, so the park stands until a connection arrives, the
    /// nursery's cancel cut, or the host's shutdown. The deadline twin
    /// folds its source-supplied span into `deadline` (the wheel arms)
    /// and carries it in `bound` (the timeout span's rendering).
    Accept {
        listener: i64,
        deadline: Option<Instant>,
        bound: Option<Duration>,
    },
    /// `net_connect(host, port)`: the staged machine's rows — the
    /// resolve stage first and the in-progress raw connect
    /// after. The row's fd releases with the
    /// wait whichever door ends it; `target`
    /// carries the "host:port" the error spans name (no table key
    /// renders it).
    Connect {
        conn: i64,
        target: String,
        deadline: Instant,
    },
    /// `http_get(url)`'s plain exchange: the staged connect, the
    /// request drain, and the response reads to the peer's close — one
    /// machine advancing a step per wake, each step's readiness
    /// re-aiming the interest and re-arming the bound; `target`
    /// carries the URL the error spans name.
    Fetch {
        fetch: i64,
        target: String,
        deadline: Instant,
    },
    /// `http_get`/`https_get` under the threadpool bridge: the owned exchange, which opens
    /// its own connection — the wait names no table row and arms no wheel entry (the twin's
    /// configured bound draws the line). `op` names the op its error spans carry, `target`
    /// the URL, `https_only` the tls tier's scheme discipline.
    OwnedFetch {
        op: &'static str,
        target: String,
        https_only: bool,
    },
    /// `net_connect` under the threadpool bridge: the owned dial, which runs the whole
    /// exchange on its twin — the twin's own resolution, then the blocking native's own
    /// open — so the wait names no table row and arms no wheel entry (the twin's
    /// configured bound draws the line). `host` and `port` are the dial's subject; the
    /// error spans render the pair as the target.
    OwnedConnect { host: String, port: u16 },
    /// `http_get`/`https_get`'s TLS exchange: the staged connect, the
    /// rustls handshake, the request's records, and the response reads
    /// to the session's end — the session's own wants-read/wants-write
    /// steering mapped onto readiness interests, one step of the
    /// machine per wake (each step re-aiming the interest and re-arming
    /// the bound); `op` names the op the error spans carry (the
    /// routing body or the direct op), `target` the URL.
    TlsFetch {
        fetch: i64,
        op: &'static str,
        target: String,
        deadline: Instant,
    },
    /// `net_accept_tls(lid)`'s machine: the accept on the listener's
    /// readability, then the staged rustls handshake over the accepted
    /// stream — the tls tier's server machine, one step per wake
    /// (each step re-aiming the interest and re-arming the bound),
    /// the completion registering the stream with its session under
    /// the pre-minted id; `accept` carries the machine row's id (that
    /// same id), `target` the listener id the error spans name.
    TlsAccept {
        accept: i64,
        target: String,
        deadline: Instant,
    },
    /// `proc_read`/`proc_read_err(pid, max)`:
    /// the child's pipe IS an fd, so the readable wake performs one
    /// read (at most `max` bytes) and answers its string span; the
    /// empty string is the pipe's orderly end. Linux parked twin only
    /// — the pipes own no portable non-blocking shape elsewhere.
    ProcRead {
        pid: i64,
        pipe: ProcPipe,
        max: usize,
        deadline: Instant,
    },
    /// `proc_wait(pid)`: the exit interest rides a pidfd — the readable wake (the child exited)
    /// reaps the status non-blockingly and answers it idempotently
    /// over the reaped word; a spurious wake (the child still runs)
    /// leaves the wait standing.
    ProcWait { pid: i64, deadline: Instant },
    /// `sleep(nanos)`: the timer-only wait — no IO interest, no
    /// deregistration target, the wheel's own firing IS the
    /// completion, answering the unit word (the time face's own op).
    Sleep { deadline: Instant },
    /// `timeout(nanos, thunk)`: the calling fiber parks until its racer
    /// answers or the deadline passes — no IO interest, the wheel's firing
    /// the deadline door (the racer's completion ends the wait through the
    /// fiber's own delivery, leaving a stale token the pop drops). The
    /// parked fiber is the race's owner; the race itself is nursery
    /// state, and the wait carries no nanos because the failure answer
    /// is the bare `timed_out` class span.
    Timeout { deadline: Instant },
    /// `chan_send_deadline`/`chan_recv_deadline`: the calling fiber
    /// parks with its waiter entry already in the channel's own queue
    /// (`sender` names which queue) and the deadline armed on the wheel.
    /// The wheel's firing is the deadline door: the loser's entry
    /// deregisters from that queue — the sender's staged span dropping
    /// with it, its counts the parked frame's own — and the parked call
    /// answers the io taxonomy's `timed_out` span, exactly the timer
    /// race's loser shape. A waking peer's release performs the same
    /// deregistration through the win door, dropping the row before the
    /// wheel can ever fire it. No IO interest: the waking peer is the
    /// resumer, the wheel the only other door.
    ChanDeadline {
        chan: RefId,
        sender: bool,
        deadline: Instant,
    },
}

/// Which handle table one close seam closed: the close natives note
/// the id under its seam, the dispatcher's wake door reading the note
/// to find the parked waits the closed handle names (the net data
/// waits a connection, the accept a listener, the proc waits a
/// child).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloseSeam {
    /// `net_close` — the connection table's id a recv or send names.
    NetConn,
    /// `net_listener_close` — the listener table's id an accept names.
    NetListener,
    /// `proc_close` — the process table's id a proc wait names.
    Proc,
}

/// Which of a spawned child's pipes a proc read waits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcPipe {
    /// The child's stdout.
    Out,
    /// The child's stderr.
    Err,
}

impl ProcPipe {
    /// The read row's own name, the error span's prefix.
    #[must_use]
    pub fn op_name(self) -> &'static str {
        match self {
            Self::Out => "proc_read",
            Self::Err => "proc_read_err",
        }
    }
}

impl WorldWait {
    /// A recv wait's constructor (the native's clamped max rides in).
    #[must_use]
    pub fn recv(conn: i64, max: usize, deadline: Instant) -> Self {
        Self::Recv {
            conn,
            max,
            deadline,
            raw: false,
            bound: None,
        }
    }

    /// The binary read's wait: the same row, the answer the bytes.
    #[must_use]
    pub fn recv_raw(conn: i64, max: usize, deadline: Instant) -> Self {
        Self::Recv {
            conn,
            max,
            deadline,
            raw: true,
            bound: None,
        }
    }

    /// The deadline member's read wait: the source-supplied span folds
    /// into the deadline (the wheel's line) and rides in `bound` (the
    /// timeout span's rendering), `raw` picking the binary face.
    #[must_use]
    pub fn recv_bounded(conn: i64, max: usize, raw: bool, bound: Duration) -> Self {
        Self::Recv {
            conn,
            max,
            deadline: Instant::now() + bound,
            raw,
            bound: Some(bound),
        }
    }

    /// Whether this recv wait answers the raw bytes face.
    #[must_use]
    pub fn recv_raw_face(&self) -> bool {
        match self {
            Self::Recv { raw, .. } => *raw,
            _ => false,
        }
    }

    /// A send wait's constructor (the staged bytes copied once at park
    /// time; the frame's own word keeps its count where it stood).
    #[must_use]
    pub fn send(conn: i64, data: Vec<u8>, deadline: Instant) -> Self {
        Self::Send {
            conn,
            data,
            deadline,
            bound: None,
        }
    }

    /// The deadline member's send wait: the source-supplied span the
    /// deadline and the rendering alike.
    #[must_use]
    pub fn send_bounded(conn: i64, data: Vec<u8>, bound: Duration) -> Self {
        Self::Send {
            conn,
            data,
            deadline: Instant::now() + bound,
            bound: Some(bound),
        }
    }

    /// A sleep wait's constructor: the requested span already folded
    /// into its deadline, the wheel the only wake there is.
    #[must_use]
    pub fn sleep(deadline: Instant) -> Self {
        Self::Sleep { deadline }
    }

    /// A channel deadline wait's constructor: the channel word the
    /// deregistration names, `sender` whether the parked entry stands
    /// in the sender queue (the recv loser parks in the receiver
    /// queue), and the requested span folded into its deadline.
    #[must_use]
    pub fn chan_deadline(chan: RefId, sender: bool, deadline: Instant) -> Self {
        Self::ChanDeadline {
            chan,
            sender,
            deadline,
        }
    }

    /// An accept wait's constructor (the listener's own handle rides
    /// in; the park is unbounded — the signal is its backstop, every other
    /// op's deadline discipline unchanged).
    #[must_use]
    pub fn accept(listener: i64) -> Self {
        Self::Accept {
            listener,
            deadline: None,
            bound: None,
        }
    }

    /// The deadline member's accept wait: the source-supplied span arms
    /// the wheel (the fired wait answers the timeout span at the
    /// generic deadline door) and renders it.
    #[must_use]
    pub fn accept_bounded(listener: i64, bound: Duration) -> Self {
        Self::Accept {
            listener,
            deadline: Some(Instant::now() + bound),
            bound: Some(bound),
        }
    }

    /// An owned exchange's constructor (the threadpool bridge's shape): the URL the error
    /// spans name and the tls tier's scheme discipline.
    #[must_use]
    pub fn owned_fetch(op: &'static str, target: &str, https_only: bool) -> Self {
        Self::OwnedFetch {
            op,
            target: target.to_owned(),
            https_only,
        }
    }

    /// A bridged connect wait's constructor: the host and port the twin dials (the
    /// error spans' target the pair's own rendering).
    #[must_use]
    pub fn owned_connect(host: &str, port: u16) -> Self {
        Self::OwnedConnect {
            host: host.to_owned(),
            port,
        }
    }

    /// A connect wait's constructor: the pending connect's row id, the
    /// "host:port" the error spans name, and the configured net
    /// timeout restated as the deadline.
    #[must_use]
    pub fn connect(conn: i64, target: String, deadline: Instant) -> Self {
        Self::Connect {
            conn,
            target,
            deadline,
        }
    }

    /// A fetch wait's constructor: the exchange machine's row id, the
    /// URL the error spans name, and the first stage's bound (every
    /// later step re-arming it).
    #[must_use]
    pub fn fetch(fetch: i64, target: String, deadline: Instant) -> Self {
        Self::Fetch {
            fetch,
            target,
            deadline,
        }
    }

    /// A TLS fetch wait's constructor: the machine's row id, the op
    /// name its error spans carry, the URL the spans name, and the
    /// first stage's bound (every later step re-arming it).
    #[must_use]
    pub fn tls_fetch(fetch: i64, op: &'static str, target: String, deadline: Instant) -> Self {
        Self::TlsFetch {
            fetch,
            op,
            target,
            deadline,
        }
    }

    /// An accept-tls wait's constructor: the machine's row id, the
    /// listener id the error spans name, and the first stage's bound
    /// (every later step re-arming it).
    #[must_use]
    pub fn tls_accept(accept: i64, target: String, deadline: Instant) -> Self {
        Self::TlsAccept {
            accept,
            target,
            deadline,
        }
    }

    /// A proc read wait's constructor: the child's handle, the pipe
    /// the read addresses, the clamped max, and the process face's
    /// configured bound as the deadline.
    #[must_use]
    pub fn proc_read(pid: i64, pipe: ProcPipe, max: usize, deadline: Instant) -> Self {
        Self::ProcRead {
            pid,
            pipe,
            max,
            deadline,
        }
    }

    /// A proc wait wait's constructor: the child's handle and the
    /// process face's configured bound restated as the deadline.
    #[must_use]
    pub fn proc_wait(pid: i64, deadline: Instant) -> Self {
        Self::ProcWait { pid, deadline }
    }

    /// The wait's deadline, `None` for the one wait left unbounded (the
    /// quiet accept — the signal is its backstop)
    /// and the park the wheel never arms.
    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        match self {
            Self::Recv { deadline, .. }
            | Self::Send { deadline, .. }
            | Self::Connect { deadline, .. }
            | Self::Fetch { deadline, .. }
            | Self::TlsFetch { deadline, .. }
            | Self::TlsAccept { deadline, .. }
            | Self::ProcRead { deadline, .. }
            | Self::ProcWait { deadline, .. }
            | Self::Sleep { deadline }
            | Self::Timeout { deadline, .. }
            | Self::ChanDeadline { deadline, .. } => Some(*deadline),
            // the plain accept's park is unbounded (the signal its backstop; the deadline
            // twin's own span arms above) and the bridge's owned exchange and dial bound
            // themselves with the twin's net timeout: no wheel entry stands
            Self::Accept { deadline, .. } => *deadline,
            Self::OwnedFetch { .. } | Self::OwnedConnect { .. } => None,
        }
    }

    /// The source-supplied bound the deadline members arm (`None` the
    /// configured wait bound): the timeout span's rendering names the
    /// span the caller asked for, never the host's default.
    #[must_use]
    pub fn user_bound(&self) -> Option<Duration> {
        match self {
            Self::Recv { bound, .. } | Self::Send { bound, .. } | Self::Accept { bound, .. } => {
                *bound
            },
            _ => None,
        }
    }

    /// The handle id the wait names, `None` when no table key names
    /// the wait. A recv or send names a connection; an accept names
    /// the listener; a connect names its pending row; a fetch's
    /// transport stays inside its machine (the registration site
    /// resolves it there) and the sleep names nothing. The
    /// error-span's target rendering is [`WorldWait::target`]'s own.
    #[must_use]
    pub fn conn(&self) -> Option<i64> {
        match self {
            Self::Recv { conn, .. } | Self::Send { conn, .. } | Self::Connect { conn, .. } => {
                Some(*conn)
            },
            Self::Accept { listener, .. } => Some(*listener),
            Self::ProcRead { pid, .. } | Self::ProcWait { pid, .. } => Some(*pid),
            Self::Fetch { .. }
            | Self::TlsFetch { .. }
            | Self::TlsAccept { .. }
            | Self::OwnedFetch { .. }
            | Self::OwnedConnect { .. }
            | Self::Sleep { .. }
            | Self::Timeout { .. }
            | Self::ChanDeadline { .. } => None,
        }
    }

    /// Whether the wait watches the handle `seam` names as closed — the
    /// close-wake door's filter (the staged machines' rows name ids no
    /// close seam addresses, so they never wake here).
    #[must_use]
    pub(crate) fn watches(&self, seam: CloseSeam, id: i64) -> bool {
        match (seam, self) {
            (CloseSeam::NetConn, Self::Recv { conn, .. } | Self::Send { conn, .. }) => *conn == id,
            (CloseSeam::NetListener, Self::Accept { listener, .. }) => *listener == id,
            (CloseSeam::Proc, Self::ProcRead { pid, .. } | Self::ProcWait { pid, .. }) => {
                *pid == id
            },
            _ => false,
        }
    }

    /// The wait's error-span target: the "host:port" or URL the
    /// machine waits name (no table key renders it), the handle id
    /// every table-keyed wait answers instead.
    #[must_use]
    pub fn target(&self) -> String {
        match self {
            Self::Connect { target, .. }
            | Self::Fetch { target, .. }
            | Self::TlsFetch { target, .. }
            | Self::TlsAccept { target, .. }
            | Self::OwnedFetch { target, .. } => target.clone(),
            Self::OwnedConnect { host, port } => format!("{host}:{port}"),
            _ => self.conn().map(|conn| conn.to_string()).unwrap_or_default(),
        }
    }

    /// The direction the wait watches, `None` for the timer-only wait
    /// (no IO interest stands). The staged machines' resolve stage
    /// (a connect or fetch row whose hostname is still resolving)
    /// answers the readable eventfd instead — the dispatcher resolves
    /// the stage's own direction through the net tables at
    /// registration (a direction the wait's static shape cannot name).
    #[must_use]
    pub fn direction(&self) -> Option<Direction> {
        match self {
            // the readable wakes: a received connection, a bound
            // listener's pending accept (the tls accept machine's own
            // first stage the same door), a pipe holding the child's
            // bytes, a pidfd holding its exit
            Self::Recv { .. }
            | Self::Accept { .. }
            | Self::TlsAccept { .. }
            | Self::ProcRead { .. }
            | Self::ProcWait { .. } => Some(Direction::Read),
            // a connect parks on the writability its completion
            // reports; a fetch starts at its connect-or-write stage,
            // the machine re-aiming the interest at its later steps
            Self::Send { .. }
            | Self::Connect { .. }
            | Self::Fetch { .. }
            | Self::TlsFetch { .. } => Some(Direction::Write),
            Self::Sleep { .. }
            | Self::Timeout { .. }
            | Self::ChanDeadline { .. }
            | Self::OwnedFetch { .. }
            | Self::OwnedConnect { .. } => None,
        }
    }

    /// The op's own name, the error span's prefix (the native's own
    /// message shape, shared by the parked wake's completion).
    #[must_use]
    pub fn op_name(&self) -> &'static str {
        match self {
            Self::Recv { raw, bound, .. } => match (*raw, bound.is_some()) {
                (true, true) => "net_recv_raw_deadline",
                (true, false) => "net_recv_raw",
                (false, true) => "net_recv_deadline",
                (false, false) => "net_recv",
            },
            Self::Send { bound, .. } => {
                if bound.is_some() {
                    "net_send_deadline"
                } else {
                    "net_send"
                }
            },
            Self::Accept { bound, .. } => {
                if bound.is_some() {
                    "net_accept_deadline"
                } else {
                    "net_accept"
                }
            },
            Self::Connect { .. } | Self::OwnedConnect { .. } => "net_connect",
            Self::Fetch { .. } => "http_get",
            Self::OwnedFetch { op, .. } | Self::TlsFetch { op, .. } => op,
            Self::TlsAccept { .. } => "net_accept_tls",
            Self::ProcRead { pipe, .. } => pipe.op_name(),
            Self::ProcWait { .. } => "proc_wait",
            Self::Sleep { .. } => "time_sleep",
            Self::Timeout { .. } => "timeout",
            Self::ChanDeadline { sender, .. } => {
                if *sender {
                    "chan_send_deadline"
                } else {
                    "chan_recv_deadline"
                }
            },
        }
    }

    /// Whether the wait belongs to the process face (the io error
    /// span) rather than the net face (the net error span): the
    /// deadline, refusal, and reactor-failure paths render each
    /// face's own member shape.
    #[must_use]
    pub fn is_proc(&self) -> bool {
        matches!(self, Self::ProcRead { .. } | Self::ProcWait { .. })
    }
}

/// What a wake hands a woken fiber at its resume point.
#[derive(Clone, Debug)]
pub(crate) enum Wake {
    /// The completed op's answer, overlaid at the parked call site.
    Answer(NativeResult),
    /// A failure the fiber dies with at its resume point: it is entered
    /// so the trap attributes at the parked call, and nothing answers.
    Fault(Trap),
}

/// One live wait: the parked fiber, the pending op, and the IO handle
/// its interest registered (a timer-only wait carries none).
#[derive(Clone, Debug)]
pub(crate) struct WaitEntry {
    pub(crate) fiber: FiberId,
    pub(crate) wait: WorldWait,
    pub(crate) handle: Option<IoHandle>,
}

/// The scheduler's tables: VM state the dispatcher owns, nothing more.
#[derive(Debug, Default)]
pub(crate) struct SchedState {
    /// The live waits by token; a token is minted per registration and
    /// never reused, so a stale reactor event (an interest dropped
    /// between the poll and the delivery) finds no row and drops.
    pub(crate) waits: HashMap<u64, WaitEntry>,
    /// The next wait's token.
    next_token: u64,
    /// The deadline wheel: (deadline, token) pairs; stale tokens (the
    /// wait woke or cancelled by another door first) drop on pop.
    pub(crate) timers: BinaryHeap<Reverse<(Instant, u64)>>,
    /// The ready fibers in wake order (FIFO).
    pub(crate) run_queue: VecDeque<FiberId>,
    /// The completed answers awaiting delivery at each woken fiber's
    /// resume point — the parked call site's overlay words — and the
    /// failures a woken fiber dies with there instead.
    pub(crate) deliveries: HashMap<FiberId, Wake>,
    /// The staged cancel-cuts: fibers whose wait the cancel discipline
    /// deregistered (a raised flag, the host's shutdown) and whose
    /// sentinel cut the next entry performs in place of a wake's
    /// answer — the resume-shaped point a nursery cancel delivers at.
    pub(crate) cancels: Vec<FiberId>,
    /// The reactor poll's event buffer, the scheduler's own scratch:
    /// the capacity the poll grew stays across the wait loop's passes
    /// and calls, so a busy session's poll writes into the buffer it
    /// already owns instead of growing a fresh vector every pass.
    pub(crate) poll_events: Vec<TokenEvent>,
    /// How many standing waits hold a registered IO handle: the wait
    /// loop's one-word answer to whether the poll owns the pass,
    /// maintained at the register, finish, cancel, and re-arm doors
    /// instead of a per-pass scan over the whole wait table.
    pub(crate) io_interests: usize,
}

impl SchedState {
    /// Mints the next registration token.
    pub(crate) fn mint(&mut self) -> u64 {
        let token = self.next_token;
        self.next_token += 1;
        token
    }

    /// Whether any fiber is ready to run.
    pub(crate) fn has_ready(&self) -> bool {
        !self.run_queue.is_empty()
    }

    /// Whether anything can ever wake again: a wait standing or a
    /// timer armed. The executor's stall guard reads this.
    pub(crate) fn can_wake(&self) -> bool {
        !self.waits.is_empty() || !self.timers.is_empty()
    }

    /// Pops the next ready fiber (FIFO).
    pub(crate) fn pop_ready(&mut self) -> Option<FiberId> {
        self.run_queue.pop_front()
    }

    /// Queues a fiber ready (wake order).
    pub(crate) fn push_ready(&mut self, fiber: FiberId) {
        self.run_queue.push_back(fiber);
    }

    /// Stages one fiber's cancel-cut: the executor's pop takes the
    /// entry and performs the cut instead of entering a delivery.
    pub(crate) fn stage_cancel(&mut self, fiber: FiberId) {
        if !self.cancels.contains(&fiber) {
            self.cancels.push(fiber);
        }
    }

    /// Takes one fiber's staged cancel, `false` when none stands.
    pub(crate) fn take_cancel(&mut self, fiber: FiberId) -> bool {
        let Some(at) = self.cancels.iter().position(|&queued| queued == fiber) else {
            return false;
        };
        self.cancels.swap_remove(at);
        true
    }

    /// Takes one fiber's queued entry: a drive that enters a woken
    /// child directly (its own sweep) consumes the entry itself, so
    /// the queue never reports a fiber a drive already entered as
    /// still ready — the executor's wait would otherwise return
    /// instantly forever on a stale entry.
    pub(crate) fn take_ready(&mut self, fiber: FiberId) {
        self.run_queue.retain(|&queued| queued != fiber);
    }

    /// The nearest armed deadline, `None` when no timer stands.
    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        self.timers.peek().map(|Reverse((at, _))| *at)
    }

    /// Pops every deadline at or before `now`, answering their tokens
    /// in deadline order. The pop is where stale entries leave: a
    /// token whose wait already left the table (woken or cancelled by
    /// another door first) drops here, and so does an entry a later
    /// arm replaced — a re-armed wait records its new deadline on
    /// its row, so an entry predating the recorded one is the old
    /// arm's leftover and never fires.
    pub(crate) fn pop_expired(&mut self, now: Instant) -> Vec<u64> {
        let mut fired = Vec::new();
        while let Some(Reverse((at, token))) = self.timers.peek().copied() {
            if at > now {
                break;
            }
            self.timers.pop();
            let standing = match self.waits.get(&token) {
                // the row's recorded deadline owns the firing: an entry
                // predating it is a re-arm's leftover, never due
                Some(entry) => entry.wait.deadline().is_none_or(|due| due <= at),
                // no row stands: the wait left by another door
                None => false,
            };
            if standing {
                fired.push(token);
            }
        }
        fired
    }

    /// Arms a wait's deadline on the wheel.
    pub(crate) fn arm(&mut self, deadline: Instant, token: u64) {
        self.timers.push(Reverse((deadline, token)));
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// The deadline wheel fires in deadline order and drops stale
    /// tokens; the run queue is FIFO; the stall guard reads both
    /// tables.
    #[test]
    fn the_wheel_and_queue_discipline() {
        let mut sched = SchedState::default();
        assert!(!sched.can_wake(), "nothing armed, nothing waiting");
        let a = FiberId(1);
        let b = FiberId(2);
        sched.push_ready(a);
        sched.push_ready(b);
        assert!(sched.has_ready());
        assert_eq!(sched.pop_ready(), Some(a));
        assert_eq!(sched.pop_ready(), Some(b));
        assert_eq!(sched.pop_ready(), None);
        let t0 = sched.mint();
        let t1 = sched.mint();
        assert_ne!(t0, t1, "tokens never repeat");
        let now = Instant::now();
        sched.arm(now + Duration::from_millis(20), t1);
        sched.arm(now + Duration::from_millis(5), t0);
        assert_eq!(sched.next_deadline(), Some(now + Duration::from_millis(5)));
        assert!(sched.pop_expired(now).is_empty(), "neither due");
        // No row stands for either token, so the pop drops them here —
        // the wheel never hands the executor a token with no wait.
        assert_eq!(sched.pop_expired(now + Duration::from_millis(6)).len(), 0);
        assert_eq!(sched.pop_expired(now + Duration::from_millis(30)).len(), 0);
        assert_eq!(sched.next_deadline(), None);
    }

    /// The deadline members' wait rows: the source-supplied span folds
    /// into the deadline (the wheel's line) and rides `bound` (the
    /// timeout span's rendering), the op name the deadline member's own.
    #[test]
    fn the_bounded_wait_rows_carry_the_source_bound() {
        let bound = Duration::from_millis(50);
        let recv = WorldWait::recv_bounded(4, 8, false, bound);
        assert_eq!(recv.user_bound(), Some(bound));
        assert_eq!(recv.op_name(), "net_recv_deadline");
        let raw = WorldWait::recv_bounded(4, 8, true, bound);
        assert_eq!(raw.op_name(), "net_recv_raw_deadline");
        let send = WorldWait::send_bounded(4, vec![b'x'], bound);
        assert_eq!(send.user_bound(), Some(bound));
        assert_eq!(send.op_name(), "net_send_deadline");
        let accept = WorldWait::accept_bounded(4, bound);
        assert_eq!(accept.user_bound(), Some(bound));
        assert_eq!(accept.op_name(), "net_accept_deadline");
        assert!(
            accept.deadline().is_some(),
            "the bounded accept arms the wheel"
        );
        // the configured-bound rows render the configured bound: no
        // user bound rides
        let at = Instant::now();
        assert_eq!(WorldWait::recv(4, 8, at).user_bound(), None);
        assert_eq!(WorldWait::accept(5).op_name(), "net_accept");
        assert_eq!(WorldWait::accept(5).deadline(), None);
    }

    /// A re-armed wait's replaced entry never fires: the row records
    /// the newer deadline and the pop drops the entry predating it, so
    /// the deadline the row keeps is the only one the executor sees.
    #[test]
    fn the_wheel_drops_an_entry_a_later_arm_superseded() {
        let mut sched = SchedState::default();
        let token = sched.mint();
        let now = Instant::now();
        let early = now + Duration::from_millis(10);
        let late = now + Duration::from_millis(500);
        sched.arm(early, token);
        sched.arm(late, token);
        sched.waits.insert(token, WaitEntry {
            fiber: FiberId(1),
            wait: WorldWait::sleep(late),
            handle: None,
        });
        assert!(
            sched
                .pop_expired(now + Duration::from_millis(20))
                .is_empty(),
            "the early entry predates the recorded deadline and drops"
        );
        assert_eq!(
            sched.pop_expired(now + Duration::from_millis(600)),
            vec![token],
            "the recorded deadline fires once due"
        );
        assert_eq!(sched.pop_expired(now + Duration::from_millis(700)).len(), 0);
    }

    /// The proc waits' shape: the readable direction both interests
    /// watch, the pid the target and key, the op names the row, and
    /// the face discriminator tells the deadline path which member
    /// shape to render.
    #[test]
    fn the_proc_waits_name_their_pipe_and_exit_interests() {
        let at = Instant::now() + Duration::from_millis(5);
        let read = WorldWait::proc_read(3, ProcPipe::Out, 4096, at);
        assert_eq!(read.deadline(), Some(at));
        assert_eq!(read.conn(), Some(3));
        assert_eq!(read.direction(), Some(Direction::Read));
        assert_eq!(read.op_name(), "proc_read");
        assert_eq!(read.target(), "3");
        assert!(read.is_proc());
        let err = WorldWait::proc_read(3, ProcPipe::Err, 4096, at);
        assert_eq!(err.op_name(), "proc_read_err");
        let wait = WorldWait::proc_wait(3, at);
        assert_eq!(wait.deadline(), Some(at));
        assert_eq!(wait.conn(), Some(3));
        assert_eq!(wait.direction(), Some(Direction::Read));
        assert_eq!(wait.op_name(), "proc_wait");
        assert!(wait.is_proc());
        assert!(!WorldWait::recv(1, 8, at).is_proc());
        assert!(!WorldWait::sleep(at).is_proc());
    }

    /// The timer-only wait's shape: no connection to deregister, no
    /// direction to watch, the deadline the whole of the wait.
    #[test]
    fn the_sleep_wait_names_no_io_interest() {
        let at = Instant::now() + Duration::from_millis(5);
        let wait = WorldWait::sleep(at);
        assert_eq!(wait.deadline(), Some(at));
        assert_eq!(wait.conn(), None, "no deregistration target");
        assert_eq!(wait.direction(), None, "no readiness direction");
        assert_eq!(wait.op_name(), "time_sleep");
        assert_eq!(wait, WorldWait::Sleep { deadline: at });
    }

    /// The timeout race's wait shape: the deadline the whole of the wait,
    /// no IO interest and no handle, like the sleep it rides beside.
    #[test]
    fn the_timeout_wait_names_no_io_interest() {
        let at = Instant::now() + Duration::from_millis(5);
        let wait = WorldWait::Timeout { deadline: at };
        assert_eq!(wait.deadline(), Some(at));
        assert_eq!(wait.conn(), None, "no deregistration target");
        assert_eq!(wait.direction(), None, "no readiness direction");
        assert_eq!(wait.op_name(), "timeout");
        assert_eq!(wait.target(), "");
        assert!(!wait.watches(CloseSeam::NetConn, 0));
    }

    /// The close-wake filter: each seam names only its own table's
    /// waits, so a shared numeric id across tables never wakes the
    /// other face's waiter.
    #[test]
    fn the_close_wake_filter_names_only_its_own_table() {
        let at = Instant::now() + Duration::from_millis(5);
        let recv = WorldWait::recv(4, 8, at);
        let send = WorldWait::send(4, vec![b'x'], at);
        let accept = WorldWait::accept(4);
        let read = WorldWait::proc_read(4, ProcPipe::Out, 8, at);
        let wait = WorldWait::proc_wait(4, at);
        let connect = WorldWait::connect(4, "h:1".into(), at);
        assert!(recv.watches(CloseSeam::NetConn, 4));
        assert!(send.watches(CloseSeam::NetConn, 4));
        assert!(!recv.watches(CloseSeam::NetConn, 5));
        assert!(!accept.watches(CloseSeam::NetConn, 4));
        assert!(accept.watches(CloseSeam::NetListener, 4));
        assert!(!accept.watches(CloseSeam::Proc, 4));
        assert!(read.watches(CloseSeam::Proc, 4));
        assert!(wait.watches(CloseSeam::Proc, 4));
        assert!(!read.watches(CloseSeam::NetConn, 4));
        assert!(!connect.watches(CloseSeam::NetConn, 4));
    }

    /// The quiet accept's shape: the listener its interest watches, no
    /// deadline the wheel ever arms (the signal the backstop), and the
    /// staged cancel cut the flag discipline queues.
    #[test]
    fn the_accept_wait_parks_unbounded_and_the_cut_stages() {
        let wait = WorldWait::accept(5);
        assert_eq!(wait.deadline(), None, "the signal is the backstop");
        assert_eq!(wait.conn(), Some(5));
        assert_eq!(wait.direction(), Some(Direction::Read));
        assert_eq!(wait.op_name(), "net_accept");
        let mut sched = SchedState::default();
        let fiber = FiberId(3);
        assert!(!sched.take_cancel(fiber), "nothing staged");
        sched.stage_cancel(fiber);
        sched.stage_cancel(fiber);
        assert!(sched.take_cancel(fiber), "the cut stages once");
        assert!(!sched.take_cancel(fiber), "the staged cut consumed");
    }
}
