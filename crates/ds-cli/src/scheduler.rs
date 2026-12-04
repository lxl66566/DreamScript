//! The scheduler asks the entry commands share: each flag one host ask
//! a VM door answers, its meaning keyed to the ask and never to the
//! host's platform, so one command line keeps its meaning across hosts
//! (a platform-keyed flag would break the day a host grows its
//! driver). The docs live once here and clap's flatten composes the
//! fields into each command's own surface (`ds run`/`ds repl`/`ds
//! dev`/`ds test`); `ds test`'s runner itself installs nothing, the
//! asks riding its per-test re-entry.

use clap::Args;
use ds_vm::Vm;

/// The scheduler flags the entry commands share (`#[command(flatten)]`).
/// The defaults are both asks unarmed: default off is the semantics.
#[derive(Debug, Clone, Default, Args)]
pub struct SchedulerArgs {
    /// On a host with no readiness driver, serve the completion-shaped
    /// net ops through the threadpool bridge; where a driver answers,
    /// the reactor takes the door and this flag is ignored
    #[arg(long)]
    pub threadpool_bridge: bool,
    /// Drive nursery children that pass the sendability gate on worker
    /// threads (the multithread executor); without it the single-thread
    /// executor drives every fiber
    #[arg(long)]
    pub multithread_executor: bool,
}

impl SchedulerArgs {
    /// Installs both asks over a fresh host VM in the doors' one order:
    /// the executor opt-in arms the nursery drives, then the io
    /// scheduler door takes its own precedence (the readiness driver
    /// where one answers, the bridge where the ask stands on a
    /// driverless host, the blocking natives the floor).
    pub(crate) fn install(&self, vm: &mut Vm) {
        if self.multithread_executor {
            vm.enable_multithread_executor();
        }
        vm.install_io_scheduler(ds_vm::reactor::platform_default(), self.threadpool_bridge);
    }
}
