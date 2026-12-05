//! The session's interrupt route: the process's `SIGINT` handler raises
//! the flag the VM's quanta door consumes, so a Ctrl-C while a submission
//! computes answers [`ds_vm::Trap::Interrupt`] instead of killing the
//! process.
//!
//! The handler is the only signal-safety-critical code here: it reads the
//! window's arming bit and stores one pulse into an atomic the drive is
//! already polling, so it allocates, prints, and locks nothing. The flag
//! lives in a [`OnceLock`] installed before the handler (every VM a
//! session builds holds a clone), so the handler's read never waits on an
//! initializer.
//!
//! The route is armed only across a submission's compute window. A
//! raise inside the window is a pulse and abandons the submission alone
//! ([`ds_vm::Trap::Interrupt`], answered as no failure); a raise with
//! the window closed owns nothing, so the handler restores the
//! signal's default disposition and re-raises, and the process
//! terminates exactly as an unhandled Ctrl-C always did — the
//! interactive prompt keeps its own `Interrupted` meaning because the
//! line editor swaps its handler in for the duration of each read,
//! while a piped session's blocked read has no such owner and the C
//! library restarts it past a swallowed signal (`SA_RESTART`), so the
//! default effect is the only honest unarmed answer.
//!
//! Only Unix is routed. A Windows host answers Ctrl-C through its
//! console-control handler (`SetConsoleCtrlHandler`), a different
//! mechanism left to the card.

use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
};

/// Whether a submission's compute window stands: the handler stores its
/// pulse only then, and a raise with the window closed terminates the
/// process through the default disposition instead.
static ARMED: AtomicBool = AtomicBool::new(false);

/// The pulse the drive's quanta door swaps down, shared with every VM a
/// session builds.
static FLAG: OnceLock<Arc<AtomicBool>> = OnceLock::new();

/// The drive's flag: a clone of the session's one pulse, so a rebuilt VM
/// keeps reading the same handler's raise.
pub(crate) fn flag() -> Arc<AtomicBool> {
    Arc::clone(FLAG.get_or_init(|| Arc::new(AtomicBool::new(false))))
}

/// Installs the process's `SIGINT` handler once the session starts.
pub(crate) fn install() {
    #[cfg(unix)]
    {
        // the flag exists before the handler can read it
        let _ = FLAG.get_or_init(|| Arc::new(AtomicBool::new(false)));
        // SAFETY: `signal` with a disposition address is the C library's
        // own contract; the handler is async-signal-safe (atomic loads and
        // stores, no allocation, no I/O, no lock), and the flag it writes
        // outlives the process. The handler stays installed while no
        // unarmed raise ever lands (an unarmed raise resets the
        // disposition and ends the process); `ds repl` owns the process,
        // and the line editor restores this handler after its own reads.
        unsafe {
            signal(SIGINT, on_sigint as *const () as usize);
        }
    }
}

/// Opens the compute window: a raise from here on lands in the flag.
pub(crate) fn arm() {
    // a pulse left over from the prompt belongs to no drive
    if let Some(flag) = FLAG.get() {
        flag.store(false, Ordering::Relaxed);
    }
    ARMED.store(true, Ordering::Relaxed);
}

/// Closes the compute window: a raise from here on terminates the
/// process through the default disposition, and a pulse that never
/// reached the drive dies here.
pub(crate) fn disarm() {
    ARMED.store(false, Ordering::Relaxed);
    if let Some(flag) = FLAG.get() {
        flag.store(false, Ordering::Relaxed);
    }
}

/// `SIGINT`'s number on every Unix platform the CLI builds for.
#[cfg(unix)]
const SIGINT: i32 = 2;

/// The default disposition's address: the null pointer on every hosted
/// C library, the value `signal` spells `SIG_DFL`.
#[cfg(unix)]
const SIG_DFL: usize = 0;

#[cfg(unix)]
unsafe extern "C" {
    /// `signal(int, void (*)(int))` with the old disposition's address
    /// as the answer. The binding takes the disposition as an address so
    /// the non-callable sentinel (`SIG_DFL`, the null address) spells too;
    /// a callable handler passes as its own address.
    fn signal(signum: i32, disposition: usize) -> usize;
    /// `raise(int)`: the async-signal-safe delivery of a signal to the
    /// calling thread's process.
    fn raise(signum: i32) -> i32;
}

/// The `SIGINT` handler. The window's arming bit picks the leg: armed,
/// one pulse lands in the flag and the submission abandons; unarmed, the
/// process takes the signal's default effect — the disposition resets
/// and the raise re-delivers, both async-signal-safe.
#[cfg(unix)]
extern "C" fn on_sigint(_signum: i32) {
    if !ARMED.load(Ordering::Relaxed) {
        unsafe {
            signal(SIGINT, SIG_DFL);
            raise(SIGINT);
        }
        return;
    }
    if let Some(flag) = FLAG.get() {
        flag.store(true, Ordering::Relaxed);
    }
}
