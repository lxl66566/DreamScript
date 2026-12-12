//! Installs the repo git hooks on build. The committed scripts under
//! `.githooks/` are the source of truth; a build copies them into `.git/hooks`
//! when the installed copy is missing, stale, or an earlier installation of
//! this same script, so a fresh clone or a wiped hooks directory picks them up
//! without a manual step. A hook that another tool owns is left untouched.

use std::{fs, io, path::Path};

/// Comment every installed hook carries; a hook without it belongs to another
/// tool and is never replaced.
const MARKER: &str = "Installed by ds-cli's build script";

/// Hook names the workspace ships under `.githooks/`.
const HOOKS: [&str; 1] = ["pre-commit"];

pub fn install(workspace: &Path) {
    // A worktree carries `.git` as a file naming the main repository's git dir,
    // and runs the hooks installed there.
    let git = workspace.join(".git");
    if !git.is_dir() {
        return;
    }
    for hook in HOOKS {
        let src = workspace.join(".githooks").join(hook);
        // Editing a hook script reruns the build script, which reinstalls it.
        println!("cargo:rerun-if-changed={}", src.display());
        if let Ok(script) = fs::read(&src) {
            install_one(&git.join("hooks").join(hook), &script);
        }
    }
}

fn install_one(dst: &Path, script: &[u8]) {
    match fs::read(dst) {
        Ok(existing) if existing == script => return,
        Ok(existing) if !owned(&existing) => return,
        _ => {},
    }
    // A hook is a convenience: an unwritable git dir must not fail the build.
    let _ = write(dst, script);
}

/// Whether an installed hook came from this installer or from the earlier
/// cargo-husky setup, so replacing it loses nobody's script.
fn owned(existing: &[u8]) -> bool {
    let existing = String::from_utf8_lossy(existing);
    existing.contains(MARKER) || existing.contains("This hook was set by cargo-husky")
}

fn write(dst: &Path, script: &[u8]) -> io::Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(dst, script)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dst, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}
