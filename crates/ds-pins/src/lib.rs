//! Instruction-count pin host.
//!
//! The library carries two seams: the tiered kernel-VM setup
//! (`kernel_vm`) every gungraun kernel and the pin_bake binary share at
//! their `Vm::new` site, reading the forced-tier selector, and the
//! kernel chain (`kernel_chain`) the real-source consumers share — the
//! benchmark kernels' files through the `ds run` compile chain.
//! `benches/` holds the gungraun kernels over ds-vm's interpreter paths
//! and `tests/pin_bake.rs` asserts their committed Callgrind counts on
//! every optimized-profile gate run. Both live outside ds-vm so the
//! harness's dependency graph never reaches ds-vm's test binaries.
//! `examples/opcode_census.rs` is the superinstruction evidence tool: it lowers
//! the benchmark kernels through the compiler chain and prints the opcode
//! frequencies and adjacent-pair coverage a fusion has to be chosen from.

pub mod kernel_chain;
pub mod kernel_vm;

pub use kernel_vm::{
    ForcedTier, SEAM_MODULE, SEAM_SUM, TIER_ENV, drive_seam, forced_tier, open_vm, open_vm_forced,
    open_vm_module_forced,
};
