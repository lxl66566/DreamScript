---
id: rtaudit-chunked-fuzz-seam
description: Give the chunked decoder a fuzz seam (doc(hidden) pub or cfg(fuzzing)) and a cargo-fuzz target over parse_response/decode_chunked
status: done
priority: 2
type: task
tags: [M5, net, fuzz]
assignee: lane-r1-fuzz
created_at: 2026-12-04T22:24:48.617253938Z
updated_at: 2026-12-04T22:46:30.308245157Z
done_at: 2026-12-04T22:46:30.308245157Z
---
The chunked transfer-coding decoder landed 2026-12-05 (24a49dbd) with in-module unit tests alone: `decode_chunked` and `parse_response` are `pub(crate)` in `crates/ds-vm/src/net.rs:893` and `crates/ds-vm/src/net.rs:781`, and the `net` module is private (`crates/ds-vm/src/lib.rs:127`), so no cargo-fuzz target can drive the framing machine — `fuzz/Cargo.toml` has no seam into it and the reader-side invariants (size-line hex acceptance, extension dropping, trailer scanning, the cap arithmetic) are the exact class arbitrary bytes shake out. The framing's own refusal shapes are pinned only by `the_chunked_framing_refuses_its_cuts_and_garbage` (`crates/ds-vm/src/net.rs:2278`). The landing needs a boundary decision first: a `#[doc(hidden)] pub` parse seam (widening ds-vm's API for the fuzz crate) versus a `#[cfg(fuzzing)]` gate (keeps the release surface untouched). Human-initiated (machine audit lane w25, fresh runtime-platform round 1).

## Ruled (2026-12-05, machine, coordinator)

The seam is a cfg(fuzzing) re-export: the decoder becomes reachable to the fuzz crate only under the fuzzing cfg, the release build's public surface stays byte-identical, and doc(hidden) pub is rejected as a permanent API leak for a testing need. Land the bridge and the target in one commit.
Landed 2026-12-05 (lane-r1-fuzz): the seam is the ruled cfg(fuzzing) re-export — `#[cfg(fuzzing)] pub use net::{HttpResponse, NET_CAP, decode_chunked, parse_response}` at the crate root (crates/ds-vm/src/lib.rs), the two decode fns and the response record `pub` inside the private `net` module (release-invisible; rustc refuses a `pub use` of `pub(crate)` items, E0364/E0365, so pub-in-private-module is the bridge's shape, the fields staying `pub(crate)` and opaque), with the workspace lints declaring `cfg(fuzzing)` known (`unexpected_cfgs` check-cfg) so the `-D warnings` clippy gate stays green. The target `fuzz_net_frame` drives the chunked decode and the response parse over arbitrary bytes, pinning no-panic and a decoded body never past `NET_CAP`; no nextest mirror rides it — the seam is cfg-only, the framing's refusal shapes stay pinned by the decoder's unit tests. Verified both directions: release `cargo check -p ds-vm --all-targets` green (the surface byte-identical, the bridge cfg'd out), plain `cargo check --bin fuzz_net_frame` in fuzz/ failing E0425 on the missing re-export (the bridge exists only under the fuzzer's own cfg), and `RUSTFLAGS=--cfg fuzzing cargo check --bin fuzz_net_frame` green (the bridge reachable).
