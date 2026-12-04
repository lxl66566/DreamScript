//! The threadpool bridge: the completion-shaped twin of the blocking net ops, for a
//! host with no readiness driver (macOS and Windows before their kqueue/IOCP rounds).
//! A parked op hands its subject — an owned clone of the socket or the listener — to a
//! side thread that runs the blocking twin, and posts the answer as a plain value; the
//! executor drains the posted answers at its wait seam and stages them at the parked
//! call sites.
//!
//! The bridge is not a reactor: the readiness-shaped rows (`net_connect`, the staged
//! TLS machines, the proc pidfd rows) have no thread-side completion twin, so a host
//! enabling the bridge still blocks on a connect — the asymmetry the readiness/
//! completion trait split owns at its own seam. Each twin bounds itself with the
//! configured net timeout, and the VM's death closes the door and joins the threads,
//! so a parked op leaves no thread holding a subject behind.
//!
//! Nothing but the answer crosses the thread boundary: the twin owns its subject
//! exclusively and touches no RC, no fiber and no VM state, so the driving thread
//! renders the answer where the parked fiber's store is reachable.

use std::{
    io::{self, ErrorKind, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Condvar, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crate::net::{self, ACCEPT_POLL};

/// The reactor poll's bound while a twin stands: a twin's post wakes the bridge's own
/// cell, never the reactor, so a wait world mixing reactor interests with a standing
/// twin bounds its poll and re-drains the posted answers within one round.
pub(crate) const DRAIN_POLL: Duration = Duration::from_millis(100);

/// One offloaded op's answer: the subject already left the VM's table (or was never in
/// one), so the completion is a plain value — its rendering happens on the driving
/// thread, in the parked fiber's own store.
#[derive(Debug)]
pub(crate) enum Completion {
    /// `net_recv`: the bytes the twin read, or the normalized failure.
    Recv(io::Result<Vec<u8>>),
    /// `net_send`: the drain's unit answer, or the normalized failure.
    Send(io::Result<()>),
    /// `net_accept`: the accepted stream, or the bound's expiry.
    Accept(io::Result<TcpStream>),
    /// The owned http(s) exchange: the parsed response, or the normalized failure.
    Fetch(io::Result<net::HttpResponse>),
    /// The host's stop flag cut the twin before the op answered: the parked fiber
    /// dies with the shutdown trap (the blocking twin's own mapping).
    Shutdown,
    /// No twin could stand (the thread ceiling), or the op's subject left the table:
    /// the wait answers a refusal span instead of the op's own.
    Refused { detail: String },
}

/// The bridge's thread pool: the posted answers, the wake the executor waits on, and
/// the twins' own handles. `Clone` so a spawn site can hold the pool across a table
/// borrow; the last handle's drop closes the door and joins the threads.
#[derive(Debug, Clone)]
pub(crate) struct Bridge {
    state: Arc<State>,
}

#[derive(Debug, Default)]
struct State {
    /// The posted answers and the twins still running: the executor's wait reads
    /// both under the one lock its wake shares.
    queue: Mutex<Queue>,
    /// The executor's wake: a twin's post signals it.
    wake: Condvar,
    /// The twins' handles, joined when the door closes.
    threads: Mutex<Vec<JoinHandle<()>>>,
    /// Whether the door has closed (the VM went away): a late post drops its answer.
    closed: AtomicBool,
}

#[derive(Debug, Default)]
struct Queue {
    /// The answers posted and not yet drained, in post order.
    posted: Vec<(u64, Completion)>,
    /// The twins still running: a nonzero count means an answer is coming.
    standing: usize,
}

/// Whether one io attempt answers the bounded retry: the OS timeout's expiry, a
/// would-block, and a host signal that moved nothing (the socket faces' own
/// retry sides).
fn retries(err: &io::Error) -> bool {
    err.kind() == ErrorKind::TimedOut || net::attempt_side(err).stands()
}

/// The twin's deadline failure, the normalized timeout every bounded twin answers.
fn bounded(timeout: Duration) -> io::Error {
    io::Error::new(ErrorKind::TimedOut, format!("timed out after {timeout:?}"))
}

/// A panicking twin's refusal detail: the payload's message when it carries one, a
/// generic line otherwise.
fn panic_detail(payload: &(dyn std::any::Any + Send)) -> String {
    let message = payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "no message".to_owned());
    format!("the offload twin panicked: {message}")
}

impl Bridge {
    /// One empty pool; no thread runs until a wait offloads.
    pub(crate) fn new() -> Self {
        Self {
            state: Arc::new(State::default()),
        }
    }

    /// Spawns one twin that owns its subject and answers the completion: the thread
    /// posts under `token`, and the executor stages the answer at that token's parked
    /// call site. A refused spawn answers the wait's refusal span now.
    pub(crate) fn spawn(&self, token: u64, run: impl FnOnce() -> Completion + Send + 'static) {
        {
            let mut queue = self.state.queue.lock().expect("the bridge's queue");
            queue.standing += 1;
        }
        // the twin holds no strong handle: the VM's own handle keeps the pool alive, so
        // the door's drop runs on the driving thread and never joins a thread from itself
        let state = Arc::downgrade(&self.state);
        let spawned = thread::Builder::new()
            .name("ds-bridge".into())
            .spawn(move || {
                // a twin's death must still answer its parked wait: the catch turns a
                // panic into the refusal span, so no executor wait blocks on a thread
                // that will never post
                let completion = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
                    Ok(completion) => completion,
                    Err(payload) => Completion::Refused {
                        // &*payload, never &payload: &Box coerces by un-sizing the box as the
                        // concrete type, so downcast silently misses the inner panic value
                        detail: panic_detail(&*payload),
                    },
                };
                if let Some(state) = Weak::upgrade(&state) {
                    state.post(token, completion);
                }
            });
        match spawned {
            Ok(handle) => {
                self.state
                    .threads
                    .lock()
                    .expect("the bridge's handles")
                    .push(handle);
            },
            Err(err) => self.state.post(token, Completion::Refused {
                detail: format!("cannot spawn the offload thread: {err}"),
            }),
        }
    }

    /// Whether an answer is posted or a twin still runs: the executor's wait reads the
    /// pool rather than the reactor or the wheel while this stands.
    pub(crate) fn pending(&self) -> bool {
        let queue = self.state.queue.lock().expect("the bridge's queue");
        !queue.posted.is_empty() || queue.standing > 0
    }

    /// Takes every posted answer in post order, dropping none: a refresh no twin has to
    /// signal answers empty.
    pub(crate) fn drain(&self) -> Vec<(u64, Completion)> {
        std::mem::take(&mut self.state.queue.lock().expect("the bridge's queue").posted)
    }

    /// Waits up to `timeout` for a twin's post (`None` waits as long as a twin runs):
    /// whether an answer stands. A quiet pool answers at once.
    pub(crate) fn wait(&self, timeout: Option<Duration>) -> bool {
        let mut queue = self.state.queue.lock().expect("the bridge's queue");
        let deadline = timeout.map(|span| Instant::now() + span);
        loop {
            if !queue.posted.is_empty() {
                return true;
            }
            if queue.standing == 0 {
                return false;
            }
            queue = match deadline {
                Some(at) => {
                    let left = at.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return false;
                    }
                    self.state
                        .wake
                        .wait_timeout(queue, left)
                        .expect("the bridge's wake")
                        .0
                },
                None => self.state.wake.wait(queue).expect("the bridge's wake"),
            };
        }
    }
}

impl State {
    /// Publishes one answer and wakes the executor's wait. A closed door — or a post
    /// with no twin standing (the spawn's own refusal) — keeps the count honest.
    fn post(&self, token: u64, completion: Completion) {
        let mut queue = self.queue.lock().expect("the bridge's queue");
        queue.standing = queue.standing.saturating_sub(1);
        if self.closed.load(Ordering::Relaxed) {
            return;
        }
        queue.posted.push((token, completion));
        self.wake.notify_all();
    }
}

impl Drop for State {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Relaxed);
        let threads = std::mem::take(&mut *self.threads.lock().expect("the bridge's handles"));
        // every twin bounds itself with the configured net timeout, so the door's join
        // is bounded too: a subject never outlives the VM
        for handle in threads {
            let _ = handle.join();
        }
    }
}

/// The recv twin: one bounded read on the subject's clone. The clone shares the table
/// row's open-file description, so the blocking mode is not the twin's own: a would-block
/// may be the OS read timeout's expiry or a reactor installed midflight flipping the row
/// non-blocking — either retries to the configured deadline, never an early answer.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn recv_twin(mut stream: TcpStream, max: usize, timeout: Duration) -> Completion {
    let deadline = Instant::now() + timeout;
    let _ = stream.set_read_timeout(Some(timeout));
    let mut buf = vec![0; max];
    loop {
        match stream.read(&mut buf) {
            Ok(n) => {
                buf.truncate(n);
                return Completion::Recv(Ok(buf));
            },
            Err(err) if retries(&err) => {
                if Instant::now() >= deadline {
                    return Completion::Recv(Err(bounded(timeout)));
                }
                thread::sleep(ACCEPT_POLL);
            },
            Err(err) => return Completion::Recv(Err(net::normalize(err, timeout))),
        }
    }
}

/// The send twin: one full drain of `data` on the subject's clone, bounded by the
/// configured deadline — a would-block (the write timeout's expiry, or a midflight
/// non-blocking flip of the shared description) retries, a partial write resumes from
/// its own offset.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn send_twin(mut stream: TcpStream, data: Vec<u8>, timeout: Duration) -> Completion {
    let deadline = Instant::now() + timeout;
    let _ = stream.set_write_timeout(Some(timeout));
    let mut written = 0;
    while written < data.len() {
        match stream.write(&data[written..]) {
            Ok(n) => written += n,
            Err(err) if retries(&err) => {
                if Instant::now() >= deadline {
                    return Completion::Send(Err(bounded(timeout)));
                }
                thread::sleep(ACCEPT_POLL);
            },
            Err(err) => return Completion::Send(Err(net::normalize(err, timeout))),
        }
    }
    Completion::Send(Ok(()))
}

/// The accept twin: the blocking accept's bounded poll over the listener's clone — std's
/// listener carries no OS accept timeout, so the non-blocking socket polls to the
/// configured deadline, the one portable shape. The host's stop flag answers between
/// rounds with the shutdown event, the blocking twin's own cut.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn accept_twin(
    listener: TcpListener,
    timeout: Duration,
    stop: Arc<AtomicBool>,
) -> Completion {
    let _ = listener.set_nonblocking(true);
    let deadline = Instant::now() + timeout;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Completion::Shutdown;
        }
        match listener.accept() {
            Ok((stream, _)) => {
                // Windows hands the accepted socket the listener's
                // non-blocking mode, so the completion answers on a
                // blocking stream
                let _ = stream.set_nonblocking(false);
                return Completion::Accept(Ok(stream));
            },
            Err(err) if retries(&err) => {
                if Instant::now() >= deadline {
                    return Completion::Accept(Err(bounded(timeout)));
                }
                thread::sleep(ACCEPT_POLL);
            },
            Err(err) => return Completion::Accept(Err(net::normalize(err, timeout))),
        }
    }
}

/// The fetch twin: the owned http(s) exchange — the thread opens its own bounded
/// connection and runs the one request/response exchange, no VM table involved.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn fetch_twin(
    url: String,
    https_only: bool,
    timeout: Duration,
    config: Arc<rustls::ClientConfig>,
) -> Completion {
    Completion::Fetch(crate::tls::fetch_owned(&url, https_only, timeout, config))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A twin that dies mid-run still answers its parked wait: the catch turns the
    /// panic into the refusal span, so the executor's wait never blocks on a thread
    /// that will never post.
    #[test]
    fn a_panicking_twin_answers_the_refusal_span() {
        // keep the guard's own panic report out of the test log: the restore is safe
        // because the twin panics before its post, so the wait already saw it
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let bridge = Bridge::new();
        bridge.spawn(7, || panic!("the twin broke"));
        assert!(
            bridge.wait(Some(Duration::from_secs(5))),
            "the guard posted the dead twin's answer"
        );
        std::panic::set_hook(hook);
        let posted = bridge.drain();
        match posted.as_slice() {
            [(7, Completion::Refused { detail })] => {
                assert!(
                    detail.contains("the twin broke"),
                    "the refusal names the panic: {detail}"
                );
            },
            other => panic!("the dead twin answers a refusal, got {other:?}"),
        }
        assert!(
            !bridge.pending(),
            "the standing count drained with the post"
        );
    }
}
