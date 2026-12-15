//! The `ds` binary: DreamScript's command-line interface.
//!
//! `ds check` runs the static story over .ds sources or a package
//! root's member set, `ds run` executes one module — a dsmod file, a
//! .ds source compiled in-process, or a package root's entry —, `ds
//! build` compiles a .ds source to a dsmod module, `ds save` installs a
//! working-tree package into the content-addressed store (generating the
//! ds.pkg of a manifest-free root), `ds init` writes a first `ds.pkg`,
//! `ds new` does the same into a fresh subdirectory with the runnable
//! skeleton beside it, `ds link` records a local package as a path dep, `ds fmt`
//! rewrites .ds sources in place (a package root's own files included),
//! `ds info` renders a package's `.dsi`
//! API surface, `ds doc` renders the deterministic surface dumper — the
//! toolchain's language and @std reference, one target's documented
//! surface, or the error-code table —, `ds bind` binds an installed
//! package artifact's native library and reports its exported C symbols,
//! `ds repl` reads-eval-prints against the in-process pipeline
//! with a persistent session, `ds lsp` serves the language-server
//! protocol on stdin/stdout, `ds dev` drives the hot-reload loop
//! (compile, watch, swap), and `ds test` runs a package root's `tests/`
//! scripts. Every further subcommand lands when the backend it drives
//! lands — no stub commands.
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod ambient_dsmod;
mod bind;
mod build;
mod check;
mod dev;
mod doc;
mod dsi_cache;
mod fmt;
mod info;
mod lsp;
mod package;
mod render;
mod repl;
mod report;
mod run;
mod run_cache;
mod save;
mod scaffold;
mod scheduler;
mod shutdown;
mod source;
mod std_dsmod;
mod test;
mod verdict;
mod version;
mod watch;

#[derive(Debug, Parser)]
#[command(
    name = "ds",
    version = version::VERSION_LINE,
    about = "DreamScript command-line interface",
    allow_negative_numbers = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Check .ds sources statically
    Check(check::CheckArgs),
    /// Execute a dsmod module or a .ds source
    Run(run::RunArgs),
    /// Run a package root's `tests/` scripts
    Test(test::TestArgs),
    /// Compile a .ds source to a dsmod module
    Build(build::BuildArgs),
    /// Install a working-tree package into the content-addressed store
    Save(save::SaveArgs),
    /// Write a ds.pkg manifest for the current directory
    Init(scaffold::InitArgs),
    /// Create a new package directory with its runnable skeleton
    New(scaffold::NewArgs),
    /// Link a local package directory as this package's path dep
    Link(scaffold::LinkArgs),
    /// Render a package's `.dsi` API surface
    Info(info::InfoArgs),
    /// Render the language and @std reference, a target's documented surface, or the error-code
    /// table
    Doc(doc::DocArgs),
    /// Bind an installed package artifact's native library and report
    /// its exported C symbols
    Bind(bind::BindArgs),
    /// Format .ds sources in place (zero style options)
    Fmt(fmt::FmtArgs),
    /// Run one .ds source with hot reload: watch, recompile, swap
    Dev(dev::DevArgs),
    /// Interactive read-eval-print loop over the in-process pipeline
    Repl(repl::ReplArgs),
    /// Serve the language-server protocol on stdin/stdout
    Lsp(lsp::LspArgs),
    /// Print the build identity a fresh fold of a working tree answers
    #[command(hide = true)]
    BuildId(version::BuildIdArgs),
}

impl Command {
    /// Whether the subcommand drives a path that installs the host's
    /// shutdown door: `ds run` arms the drive's reactor interest, `ds
    /// dev` checks the door at every hot window (the session's drop
    /// then runs the process surface's kill-and-reap), and `ds test`
    /// carries one in both shapes — the runner reads the door to kill
    /// the running re-entry's group, the re-entry arms its own drive.
    fn owns_shutdown_door(&self) -> bool {
        matches!(self, Self::Run(_) | Self::Dev(_) | Self::Test(_))
    }

    /// The reporting format the subcommand serves, when it carries the
    /// compile-facing flag: every refusal main prints then renders
    /// through the shared writer. `ds test` and `ds repl` own their
    /// rendering and answer `None`.
    fn error_format(&self) -> Option<report::ErrorFormat> {
        match self {
            Self::Check(args) => Some(args.format.error_format),
            Self::Run(args) => Some(args.format.error_format),
            Self::Build(args) => Some(args.format.error_format),
            Self::Save(args) => Some(args.format.error_format),
            Self::Bind(args) => Some(args.format.error_format),
            Self::Info(args) => Some(args.format.error_format),
            Self::Doc(args) => Some(args.format.error_format),
            _ => None,
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let error_format = cli.command.error_format();
    // The run paths install the shutdown door on the thread that runs
    // them, and a signal mask is per-thread: the block must already
    // stand on this process's own main thread before the CLI body thread
    // spawns, or a process-directed SIGINT/SIGTERM lands here under the
    // default disposition and the door never observes the event. The
    // other subcommands leave the signals alone so Ctrl-C interrupts
    // them as ever.
    if cli.command.owns_shutdown_door()
        && let Err(error) = shutdown::block_host_signals()
    {
        eprintln!("{error:#}");
        return ExitCode::FAILURE;
    }
    // nested container drives recurse through the host's Rust frames,
    // and the structured reentry bound must answer before the platform's
    // stack probing aborts the process (the spawned default reserve is
    // small on Windows), so the whole CLI body runs on a thread with an
    // explicit large reserve — the same discipline a hosted embedder picks
    let body = std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || match cli.command {
            Command::Check(args) => check::check(&args),
            Command::Run(args) => run::run(&args),
            Command::Test(args) => test::test(&args),
            Command::Build(args) => build::build(&args).map(|()| ExitCode::SUCCESS),
            Command::Save(args) => save::save(&args).map(|()| ExitCode::SUCCESS),
            Command::Init(args) => scaffold::init(&args).map(|()| ExitCode::SUCCESS),
            Command::New(args) => scaffold::new(&args).map(|()| ExitCode::SUCCESS),
            Command::Link(args) => scaffold::link(&args).map(|()| ExitCode::SUCCESS),
            Command::Info(args) => info::info(&args).map(|()| ExitCode::SUCCESS),
            Command::Doc(args) => doc::doc(&args).map(|()| ExitCode::SUCCESS),
            Command::Bind(args) => bind::bind(&args).map(|()| ExitCode::SUCCESS),
            Command::Fmt(args) => Ok(fmt::fmt(&args)),
            Command::Dev(args) => dev::dev(&args),
            Command::Repl(args) => repl::repl(&args),
            Command::Lsp(args) => lsp::lsp(&args),
            Command::BuildId(args) => Ok(version::build_id(&args)),
        })
        .expect("the CLI body thread spawns");
    let result = body.join().unwrap_or_else(|_| {
        eprintln!("the CLI body thread died");
        Ok(ExitCode::FAILURE)
    });
    match result {
        // the subcommand reports its own exit code (diagnostics vs clean)
        Ok(code) => code,
        // every failure path is self-describing (missing files, query
        // engine errors, structured diagnostics already open with
        // `error[DSxxxx]`), so no extra prefix
        Err(error) => {
            report::refusal(error_format, &error);
            ExitCode::FAILURE
        },
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory as _;

    use super::Cli;

    /// The README's CLI table stays mechanically honest with the
    /// binary's own command set: every visible subcommand has a row and
    /// every row names a visible subcommand. The table's prose is
    /// hand-written and unpinned; the verb inventory is clap's.
    #[test]
    fn the_readme_cli_table_tracks_the_visible_commands() {
        let visible: Vec<String> = Cli::command()
            .get_subcommands()
            .filter(|command| !command.is_hide_set())
            .map(|command| command.get_name().to_owned())
            .collect();
        assert!(!visible.is_empty(), "the subcommand set resolves");
        let readme =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md"))
                .expect("README.md is checked in");
        let rows: Vec<String> = readme
            .lines()
            .filter_map(|line| line.strip_prefix("| `ds "))
            .map(|row| {
                row.split(['`', ' '])
                    .next()
                    .expect("a row leads with its verb")
                    .to_owned()
            })
            .collect();
        for name in &visible {
            assert!(
                rows.contains(name),
                "the README CLI table misses the `{name}` subcommand"
            );
        }
        for row in &rows {
            assert!(
                visible.contains(row),
                "the README CLI table names the unknown subcommand `{row}`"
            );
        }
    }
}
