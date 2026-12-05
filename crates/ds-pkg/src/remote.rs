//! The registry's git client: the same index rows and content-addressed
//! bundles the local index serves, read from a remote git repository.
//! The client shells out to the system `git` (no vendored git
//! dependency rides the crate — git's own https transport is the
//! production spelling, `file://` the local-testing one), one shallow
//! snapshot clone landing in a temp dir at the first demand and
//! serving every later demand of the same client; the local index's
//! own fetch discipline then runs over the clone unchanged, so rows
//! parse ascending-verified, pinned content re-verifies by its own
//! hash, and a verified bundle installs into the content-addressed
//! store exactly like a local-index fetch.

use std::{
    cell::RefCell,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use ds_mod::Hash128;
use tempfile::TempDir;

use crate::{
    provider::Remote,
    registry::{ArtifactFetch, INDEX_SEGMENT, Registry, checked_name},
    version::Version,
};

/// The git-remote registry client. Opening touches nothing: the first
/// demand clones the remote's HEAD once (`git clone --depth 1`) and
/// later demands read the same snapshot, so one resolution fetches the
/// registry once. The clone drops with the client, so a snapshot never
/// outlives the resolution that demanded it.
pub struct GitRegistry {
    /// The remote's URL spelling.
    url: String,
    /// The snapshot clone, materialized at the first demand; a clone
    /// that failed memoizes its refusal, so the client attempts the
    /// clone once — the first failure is the client's answer for its
    /// lifetime, and a later demand never re-runs git.
    snapshot: RefCell<Option<Result<TempDir, String>>>,
}

impl GitRegistry {
    /// Opens the registry at the remote `url`, any remote spelling the
    /// system git honors.
    #[must_use]
    pub fn open(url: &str) -> Self {
        Self {
            url: url.to_owned(),
            snapshot: RefCell::new(None),
        }
    }

    /// One fetch-hook demand: the snapshot clone serves the local
    /// index's fetch unchanged, so every verification and taxonomy the
    /// index enforces holds over the remote's bytes too. A name outside
    /// the package name grammar refuses before the clone runs, the
    /// grammar being local, and a clone carrying no index segment
    /// refuses naming the remote rather than its temp snapshot. A clone
    /// the system git cannot land — the remote unreachable, the
    /// repository missing, no git binary on the machine, a credential
    /// demand no one can answer, a remote that answers nothing inside
    /// the budget — refuses hard with git's own words, never a taxonomy
    /// answer.
    #[must_use]
    pub fn fetch(&self, name: &str, version: &Version) -> Remote {
        if let Err(reason) = checked_name(name) {
            return Remote::Refused(reason);
        }
        let snapshot = match self.ensure_snapshot() {
            Ok(snapshot) => snapshot,
            Err(message) => return Remote::Refused(message),
        };
        if !snapshot.join(INDEX_SEGMENT).is_dir() {
            return Remote::Refused(format!(
                "the registry at `{}` carries no `{INDEX_SEGMENT}` segment",
                self.url
            ));
        }
        Registry::open(&snapshot).fetch(name, version)
    }

    /// One native-artifact demand: the snapshot clone serves the local
    /// index's artifact fetch unchanged, its verified bytes feeding the
    /// caller's install exactly like a local-index fetch.
    #[must_use]
    pub fn fetch_artifact(&self, hash: Hash128) -> ArtifactFetch {
        let snapshot = match self.ensure_snapshot() {
            Ok(snapshot) => snapshot,
            Err(message) => return ArtifactFetch::Refused(message),
        };
        Registry::open(&snapshot).fetch_artifact(hash)
    }

    /// The snapshot's root, cloned at the first demand; a clone that
    /// failed memoizes its refusal, so one unreachable host costs one
    /// budget per client whatever the demanded names' count.
    fn ensure_snapshot(&self) -> Result<PathBuf, String> {
        let mut slot = self.snapshot.borrow_mut();
        match slot.as_ref() {
            Some(Ok(dir)) => return Ok(dir.path().to_path_buf()),
            Some(Err(message)) => return Err(message.clone()),
            None => {},
        }
        let dir = tempfile::tempdir()
            .map_err(|source| format!("a temp dir for the registry snapshot: {source}"))?;
        let target = dir.path().to_string_lossy().into_owned();
        match git(&["clone", "--quiet", "--depth", "1", &self.url, &target]) {
            Ok(()) => {
                let path = dir.path().to_path_buf();
                *slot = Some(Ok(dir));
                Ok(path)
            },
            Err(message) => {
                let message = format!(
                    "cloning the registry snapshot from `{}`: {message}",
                    self.url
                );
                *slot = Some(Err(message.clone()));
                Err(message)
            },
        }
    }
}

/// The snapshot clone's wall-clock budget: an unreachable host
/// otherwise rides the OS connect timeouts for minutes, and a remote
/// demanding credentials would wait forever on a prompt. A shallow
/// clone of the registry is seconds of work, so two minutes is
/// headroom for a slow link, past which the child dies and the seam
/// refuses.
const GIT_BUDGET: Duration = Duration::from_secs(120);

/// The poll tick while the clone child runs.
const GIT_POLL: Duration = Duration::from_millis(50);

/// One system-git invocation, the client's only shell-out seam: a
/// missing binary refuses by name, and a failed invocation carries
/// git's own stderr, which names the unreachable host, the missing
/// repository, or the refused transport. The child inherits no git
/// repository context, so the clone cannot bind to a repository the
/// caller happens to stand in, and it answers no prompts: an https
/// remote demanding credentials fails with git's own words instead of
/// blocking the caller on an interactive askpass.
fn git(args: &[&str]) -> Result<(), String> {
    let sub = args.first().copied().unwrap_or_default();
    let output = run_under_budget(&mut git_child(args), sub, GIT_BUDGET)?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "`git {}` failed: {}",
        args.first().copied().unwrap_or_default(),
        String::from_utf8_lossy(&output.stderr).trim()
    ))
}

/// The one git child: the repository context scrubbed, the askpass
/// helper dropped, and the terminal prompt switched off, so a remote
/// demanding credentials fails fast instead of waiting forever on an
/// interactive answer that never comes.
fn git_child(args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_ASKPASS")
        .env("GIT_TERMINAL_PROMPT", "0");
    command
}

/// One child run under a wall-clock budget: the child that exits
/// inside the budget answers with its collected output, and the child
/// that doesn't is killed and the seam refuses, naming the budget.
/// `--quiet` keeps the pipes near-empty, so collecting the output only
/// after the exit cannot wedge on a full pipe.
fn run_under_budget(
    command: &mut Command,
    sub: &str,
    budget: Duration,
) -> Result<std::process::Output, String> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|source| match source.kind() {
            std::io::ErrorKind::NotFound => "the system `git` is not installed; the remote \
                                             registry client shells out to it"
                .to_owned(),
            _ => format!("spawning git: {source}"),
        })?;
    let started = Instant::now();
    loop {
        match child
            .try_wait()
            .map_err(|source| format!("waiting on git: {source}"))?
        {
            Some(_) => {
                return child
                    .wait_with_output()
                    .map_err(|source| format!("collecting git's output: {source}"));
            },
            None if started.elapsed() >= budget => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "`git {sub}` answered nothing for {}s; killed under the git seam's fixed \
                     budget",
                    budget.as_secs()
                ));
            },
            None => std::thread::sleep(GIT_POLL),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    /// A child that outlives any test budget, per host: `sleep` on the
    /// unixes, a `ping` delay on windows (no cmd builtin is spawnable
    /// directly).
    #[cfg(unix)]
    fn slow_command() -> Command {
        let mut command = Command::new("sleep");
        command.arg("30");
        command
    }

    #[cfg(windows)]
    fn slow_command() -> Command {
        let mut command = Command::new("ping");
        command.args(["-n", "30", "127.0.0.1"]);
        command
    }

    #[test]
    fn the_git_child_answers_no_prompts_and_no_repository_context() {
        let command = git_child(&["clone", "https://example.test/registry"]);
        let mut terminal_prompt_off = false;
        for (key, value) in command.get_envs() {
            let key = key.to_string_lossy().into_owned();
            if key == "GIT_TERMINAL_PROMPT" {
                assert_eq!(value, Some(OsStr::new("0")), "the prompt switch is off");
                terminal_prompt_off = true;
            } else if matches!(
                key.as_str(),
                "GIT_ASKPASS" | "GIT_DIR" | "GIT_WORK_TREE" | "GIT_INDEX_FILE"
            ) {
                assert_eq!(value, None, "{key} must be scrubbed, not set");
            }
        }
        assert!(
            terminal_prompt_off,
            "the child must carry GIT_TERMINAL_PROMPT=0"
        );
    }

    #[test]
    fn a_child_past_the_budget_dies_named() {
        let mut slow = slow_command();
        let error = run_under_budget(&mut slow, "sleep", Duration::from_millis(150)).unwrap_err();
        assert!(error.contains("answered nothing"), "{error}");
        assert!(error.contains("budget"), "{error}");
    }

    #[test]
    fn a_child_inside_the_budget_answers_whole() {
        let mut fast = git_child(&["--version"]);
        let output =
            run_under_budget(&mut fast, "version", Duration::from_secs(30)).expect("git runs");
        assert!(output.status.success(), "a fast child answers whole");
    }
}
