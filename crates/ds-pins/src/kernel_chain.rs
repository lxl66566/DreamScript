//! The kernel chain the real-source consumers share: the benchmark
//! kernels' files through the `ds run` compile chain, so a bench, a
//! pin, or a differential leg rides the same records the wallclock
//! harness times.

use std::path::Path;

use ds_diag::Files;
use ds_lower::lower_with_comptime;
use ds_meta::analyze_owned;
use ds_mod::{Hash128, Module};
use ds_parse::{parse, parse_script};
use ds_stdlib::{AMBIENT_FILE, AMBIENT_SOURCE, world_caps};

/// The benchmark kernels' directory, resolved off this crate's manifest.
const KERNEL_DIR: &str = "benchmarks/kernels";

/// Reads one kernel-suite file beside its committed golden.
fn kernel_file(name: &str, extension: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../")
        .join(KERNEL_DIR)
        .join(format!("{name}.{extension}"));
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()))
}

/// The kernel's source, the file the wallclock harness times.
#[must_use]
pub fn source(name: &str) -> String {
    kernel_file(name, "ds")
}

/// The golden's one expected `result:` line: the workload's identity,
/// identical across every language the suite carries.
#[must_use]
pub fn golden_line(name: &str) -> String {
    kernel_file(name, "golden")
        .lines()
        .next()
        .unwrap_or_else(|| panic!("{name}: the golden carries the result line"))
        .to_owned()
}

/// Compiles one kernel source through the `ds run` chain over the real
/// ambient: the run path's analyze entry (the derive expansion over the
/// raw trees, then every downstream pass consuming the expanded ones),
/// the platform check, the affine walk, the comptime fence, and the
/// comptime lowering — the fresh cold-compile shape, no serve tier, so
/// the artifact cache plays no part.
///
/// # Panics
///
/// Panics on any chain stage's diagnostics: the kernels check clean.
#[must_use]
pub fn compiled(name: &str, source: &str) -> Module {
    let mut files = Files::new();
    let ambient = files.add_source(AMBIENT_FILE, AMBIENT_SOURCE);
    let mut asts = vec![std::sync::Arc::new(
        parse(&files, ambient).expect("the ambient parses"),
    )];
    let id = files.add_source(format!("{name}.ds"), source);
    asts.push(std::sync::Arc::new(
        parse_script(&files, id)
            .unwrap_or_else(|diags| panic!("{name} has syntax errors: {diags:?}")),
    ));
    let analyzed = analyze_owned(&files, asts, &[]);
    assert!(
        analyzed.checked.diags.is_empty(),
        "{name} does not check clean: {:?}",
        analyzed.checked.diags
    );
    let effects =
        ds_check::effects_of(&analyzed.asts[..], ds_stdlib::declared_rows(), world_caps());
    assert!(
        ds_check::check_platform(&analyzed.asts[..], &effects).is_empty(),
        "{name} fails the platform check"
    );
    let linear = ds_check::linearity_check(
        &analyzed.asts[..],
        &analyzed.package,
        &analyzed.resolutions,
        &analyzed.decls,
        &analyzed.checked,
    );
    assert!(
        linear.diags.is_empty(),
        "{name} fails the linearity check: {:?}",
        linear.diags
    );
    let hash = Hash128::compute(source.as_bytes());
    let values = ds_comptime::evaluate(name, hash, &analyzed.asts[..], &analyzed, &effects)
        .unwrap_or_else(|diags| panic!("{name} fails the comptime fence: {diags:?}"));
    lower_with_comptime(
        name,
        hash,
        &analyzed.asts[..],
        &analyzed,
        Some(&linear),
        &values,
    )
    .unwrap_or_else(|error| panic!("{name} does not lower: {error}"))
    .into_module()
}
