//! The stencil build's target decision, one source for two compilers: the
//! build script includes this module to run the gate, and the crate
//! carries it so both faces of the decision stay unit-pinned by the
//! workspace test suite (a build script's own tests never run under
//! `cargo test`).

/// Whether the target configuration is the one the stencil build
/// verifies: x86-64 Linux, the only target whose extraction judges the
/// paste contract, and the class the writer's paste modules compile
/// under. Every other configuration ships the empty table and execution
/// stays interpreted.
#[must_use]
pub fn is_verified_target(arch: &str, os: &str) -> bool {
    arch == "x86_64" && os == "linux"
}

/// Whether an extraction failure on the verified target stops the build.
/// A failure on the build host's own target is a build-host regression: a
/// compiler that stopped satisfying the paste contract must fail here
/// instead of shipping the empty table behind a warning a warm target dir
/// never replays. A cross-build compiles the stencil with its own
/// toolchain, so its failure says nothing about the paste contract and the
/// build warns and degrades instead.
#[must_use]
pub fn failure_is_regression(host: &str, target: &str) -> bool {
    host == target
}

#[cfg(test)]
mod tests {
    use super::{failure_is_regression, is_verified_target};

    // the verified face: the host builds for itself, so the extraction's
    // answer judges the paste contract and a failure stops the build
    #[test]
    fn a_failure_on_the_host_own_target_is_a_regression() {
        assert!(failure_is_regression(
            "x86_64-unknown-linux-gnu",
            "x86_64-unknown-linux-gnu"
        ));
    }

    // the degraded face: a cross-build's toolchain answers for its own
    // codegen, so the build warns and ships the empty table
    #[test]
    fn a_failure_on_a_cross_build_degrades() {
        assert!(!failure_is_regression(
            "aarch64-apple-darwin",
            "x86_64-unknown-linux-gnu"
        ));
        assert!(!failure_is_regression(
            "x86_64-pc-windows-msvc",
            "x86_64-unknown-linux-gnu"
        ));
    }

    // the gate's target class: x86-64 Linux is the one verified row, and
    // no other arch or os runs the extraction
    #[test]
    fn only_x86_64_linux_is_the_verified_target() {
        assert!(is_verified_target("x86_64", "linux"));
        assert!(!is_verified_target("aarch64", "linux"));
        assert!(!is_verified_target("x86_64", "macos"));
        assert!(!is_verified_target("", ""));
    }
}
