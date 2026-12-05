---
id: r7-cache-parse-shape
description: "The --no-ambient fold drops the parse shape: a package root serves an entry-script artifact and skips the `main` requirement"
status: done
priority: 2
type: task
tags: [cli, cache, correctness]
created_at: 2026-12-05T23:30:00Z
updated_at: 2026-12-05T15:22:41.313715993Z
done_at: 2026-12-05T15:22:41.313715993Z
---

Found by lane r7-cacheaudit while fixing the entry-display omission in the same folds (`ds-run-cache-v5`/`ds-prefix-dsi-v5`).

The parse shape is a bytecode input: `parse_script` folds an entry file's top-level statements into a synthesized `main`, `parse` keeps the member grammar, and `crates/ds-cli/tests/parse_mode_parity.rs` records the overlap file (`const a = 1`) that parses both ways. It reaches the key only indirectly, through the ambient mode: `AmbientMode::of(no_ambient, script)` (`crates/ds-cli/src/run_cache.rs:153`) yields `Session` for a script and `Package` for a package root — different ambient components — but collapses both to `NoAmbient` (`:155`, `:275`), so under `--no-ambient` the script flag never reaches `fold_components`.

Reachable wrong serve, probed live on the dev host through `target/debug/ds` with `DS_CACHE` pinned to a private dir: with `--no-ambient`, a manifest-free `foo.ds` (a struct decl, an impl, a top-level `const k = marker { }`, no `fn main`) runs clean and writes one artifact; creating `ds.pkg` beside the same file and re-running serves that artifact (`ds run cache: hit`, exit 0), while a cold package root over the identical source refuses `no lowerable `main` entry in the package` (exit 1). The script-shaped module carries the synthesized `main` the package contract requires, so the refusal is bypassed; the reverse direction cannot serve wrong code (a file with a top-level statement plus an explicit `fn main` refuses the script parse, so the two modes' successful compile sets do not overlap with different bytes — measured: for a statement-free source the two modes' artifacts differ only in the recorded entry path).

Needs a shape ruling before an edit: the parse shape is not the ambient composition, so either `CacheKeys` gains its own `script` field (and `AmbientMode::of`'s documented collapse of the two flags into one mode is retired) or the `NoAmbient` marker carries the flag (`NoAmbient { script }`). Either re-keys the root and prefix folds again (and the dep/shared folds if the component is unconditional). Pin to add: a manifest added beside a running script re-keys the entry, cold and warm alike (`crates/ds-cli/tests/run_cache.rs`, the two-directory shape `a_trap_names_the_entry_path_of_its_own_directory` already stages).

Landed (ruled by the supervisor 2026-12-09: the key carries the reading, the ambient shape keeps what it already distinguishes): `AmbientMode::NoAmbient` became `NoAmbient { script }`, `AmbientMode::of` threads the flag into it, and the fold's ambient component is `AmbientFold` — `NoAmbientScript` writes the zero marker byte every ambient-free script artifact was already keyed on (a warm script entry still hits), `NoAmbientPackage` a marker of its own, `Registered(identity)` the composition's identity the ambient shapes already folded. The dep and shared folds take `NoAmbientPackage`, since a linked member's compile is package-shaped under every reading; the root and prefix folds take the entry's reading. No package-root detection moved: the key alone separates the readings. Pins: `a_manifest_beside_a_running_script_rekeys_the_entry` (`crates/ds-cli/tests/run_cache.rs` — the ambient-free script runs and then hits warm, `ds.pkg` appears beside it, the root misses and refuses the package contract's no-lowerable-main error), `the_no_ambient_reading_rekeys_the_root_fold`, and `the_ambient_component_bytes_stay_the_warm_cache` (both `crates/ds-cli/src/run_cache.rs`).
