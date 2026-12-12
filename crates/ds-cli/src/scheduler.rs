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
/// The defaults are all asks unarmed: default off is the semantics. One
/// bool per ask is the shape clap's flatten composes, so the bundle
/// stays a flag bundle.
#[allow(clippy::struct_excessive_bools)]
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
    /// Pool the fork-join combinator drives on worker threads (the fork
    /// pool): a `par_map` frame whose children pass the admission gate
    /// drives on the pool's workers, everything the gate refuses
    /// keeping the sequential interlock byte-identically; without it
    /// the sequential drive runs every fork frame
    #[arg(long)]
    pub par: bool,
    /// Build the ds-jit tier-2 compiled entries at module install (the
    /// copy-and-patch tier): a function the lowering or the writer
    /// refuses keeps its interpreted dispatch, and a target the stencil
    /// build does not verify (anything beyond x86-64 Linux today)
    /// compiles nothing, so the ask is accepted-and-inert there.
    /// Default off: the install pays the lowering plus the compile per
    /// module, and every committed wallclock number stays tier 1
    #[arg(long)]
    pub tier2: bool,
}

impl SchedulerArgs {
    /// Installs the asks over a fresh host VM in the doors' one order:
    /// the fork-pool and executor opt-ins arm the nursery drives, then
    /// the io scheduler door takes its own precedence (the readiness
    /// driver where one answers, the bridge where the ask stands on a
    /// driverless host, the blocking natives the floor).
    pub(crate) fn install(&self, vm: &mut Vm) {
        if self.par {
            vm.enable_fork_pool();
        }
        if self.multithread_executor {
            vm.enable_multithread_executor();
        }
        vm.install_io_scheduler(ds_vm::reactor::platform_default(), self.threadpool_bridge);
    }

    /// Arms the install-time tier ask over a fresh host VM. The switch
    /// is read when a module builds (`loader::build`, the deps-first
    /// walk), so the ask arms at VM creation — beside every `Vm::new`
    /// the CLI owns — and never through [`Self::install`], which the
    /// run and test paths call after the module is already installed
    /// (arming there would arm nothing the drive sees). Idempotent, and
    /// a no-op on the default-off path.
    pub(crate) fn arm_tier2(&self, vm: &mut Vm) {
        if self.tier2 {
            vm.enable_tier2();
        }
    }
}
