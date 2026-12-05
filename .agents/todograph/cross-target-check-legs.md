---
id: cross-target-check-legs
description: ds-vm, ds-cli, ds-ffi, and ds-comptime have no local non-Linux compile leg; the two reachable legs and their blocking dependencies
status: done
priority: 3
type: task
tags: [build, ci, platform]
assignee: lane-r1-xcheck
created_at: 2026-12-04T23:10:00Z
updated_at: 2026-12-05T05:56:35.48887555Z
done_at: 2026-12-05T05:56:35.48887555Z
---
## Current state

Verified (machine, 2026-12-05): both locally reachable cross-target legs check clean for all four impure crates on the Linux dev host, so no cfg gap exists in workspace source — every blocker the earlier probes hit was host-toolchain environment, now characterized and closed. Verdict table (`cargo check` exit codes):

| crate | musl leg (`x86_64-unknown-linux-musl`) | msvc leg (`x86_64-pc-windows-msvc`, cargo-xwin) |
| --- | --- | --- |
| ds-ffi | clean, exit=0 | clean, exit=0 |
| ds-vm | clean, exit=0 | clean, exit=0 (ring needs the stdalign shim below) |
| ds-cli | clean, exit=0 (needs the host-link env fix below) | clean, exit=0 |
| ds-comptime | clean, exit=0 (needs the host-link env fix below) | clean, exit=0 |

The env shapes that closed the legs, both reproducible cross-machine:

- musl leg: inside `nix-shell -p musl` (musl-gcc over GCC 16.2.0), set `CC_x86_64_unknown_linux_musl=musl-gcc AR_x86_64_unknown_linux_musl=ar`, and unset `NIX_LDFLAGS` and `NIX_CFLAGS_COMPILE`. The shell injects the musl `-L`/`-isystem` into those two additive wrapper vars, so the host cc wrapper linked build scripts against musl and died on the glibc symbols `open64`/`fstat64`/`lseek64`/`stat64`/`mmap64`/`gnu_get_libc_version` (rustix on ds-cli, ds-jit on ds-comptime); with them unset the wrapper falls back to its embedded glibc defaults while musl-gcc's specs file keeps the musl paths for target compiles, so the vendored libffi-sys configure/make and ring/blake3/psm build unchanged.
- msvc leg: `cargo xwin check -p <crate> --target x86_64-pc-windows-msvc` (cargo-xwin 0.24.2, clang-cl 18.1.8, SDK+CRT cached under `~/.cache/cargo-xwin`). libffi-sys 4.2.2's msvc.rs path assembles win64.S under clang-cl unaided, and blake3, psm, stacker, rustix, and getrandom pass unaided too. ring 0.17.14 additionally needs `CL="-imsvc <shim dir>"` pointing at a three-line MSVC-compatible `stdalign.h` (`#define alignas _Alignas` / `#define alignof _Alignof` under `#ifndef __cplusplus`, plus `__alignas_is_defined`/`__alignof_is_defined`): the xwin UCRT no longer ships stdalign.h, nix clang-18's builtin include dir lacks it, and clang-cl's default MSVC-compat C mode does not expose `alignas` as an identifier. cc-rs declares `rerun-if-env-changed=CL`, so the shim rides through the cc crate untouched.

Earlier-leg context, unchanged: `x86_64-pc-windows-gnu` still stops at ring's and libffi-sys' C builds for want of a mingw toolchain (now moot for verification, the msvc leg covering the windows side), and `wasm32-unknown-unknown` still stops at `ds-lsp`'s tokio feature set and the dev-dependencies needing an OS. The static seam audit stands confirmed dynamically: every gated member in `ds-vm`, `ds-cli`, `ds-ffi`, and `ds-jit` carries its twin.

## How to close

Closed (machine, 2026-12-05): the legs themselves are verified and the recipes above are the only machinery a future re-run needs. No CI job was added, per the lane's boundary; if cross legs are ever wired into CI the two env shapes above are the whole setup cost, and GitHub's native windows runners already provide an MSVC environment with its own stdalign story, so the shim is a Linux-host cross-probe tool only.
