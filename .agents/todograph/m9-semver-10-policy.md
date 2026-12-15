---
id: m9-semver-10-policy
description: "Semver from 1.0 on has no operational policy: propose the breaking-change classes and land the 1.0 bump checklist"
status: open
priority: 1
type: task
tags: [M9, release]
created_at: 2026-12-14T22:07:34.410274673Z
updated_at: 2026-12-14T22:27:14.418857422Z
---
A3 rules rapid-break until 1.0, semver after; nothing operationalizes the switch. The workspace sits at 0.4.0 with four tagged releases, `release.yml` builds the eight triples behind the cross-triple dry-run gate, crates.io is ruled out (`crates-publish-policy`), and the language's distribution contract is the blake3-pinned bundle store. Missing: the policy that says what 1.0 freezes and what a post-1.0 breaking change looks like.

The slice: propose the policy for the author's ruling, then land the mechanical checklist.

Accept:
- The breaking-change policy proposal lands in the record: what counts as breaking across the language surface (a spelling, a refusal's code or meaning, a checking outcome on previously accepted source), the dsmod format majors, the @std face signatures, the bundle-store contract, and the deprecation path inside bundle distribution (how a breaking change announces and how long the old spelling rides).
- The 1.0 bump checklist lands: workspace version, the tagged-tree gate, the release dry run, the status row, and the tier-2/tier-3 tiering contracts' semver face (what a compiled-artifact consumer may rely on).
- The first post-policy change classifies by the policy as the worked example.
- The ruling itself stays the author's; this card delivers the proposal and the checklist.

## Policy draft — r19semver, 2026-12-15, machine-made, pending author review (base dd68ca5ea)

Scope statement first, because the workspace is single-versioned and unpublishable: the semver contract binds the distribution faces only — the language surface, the @std bundle face, the module/package format faces, the CLI face, and the tool-protocol face. It never binds the 21 crates' Rust APIs (crates.io is ruled out by crates-publish-policy, 2026-12-05; crate APIs change freely at any version) and never a development schedule (AGENTS 11: deferral is trigger-conditioned; the version number is a contract anchor, not a beat).

### 1. The operational test

A change is breaking iff some input the previous tag accepted and answered — source text, a `ds.pkg` manifest, artifact bytes (dsmod/dsi/bundle), a CLI invocation, a tool-protocol request — refuses, answers differently, or answers with a changed diagnostic code, class, or meaning under the new one, on the same inputs. Three standing scoping clauses: (a) reliance on a refusal is not contract — a widening (previously-refused source now accepted) is never breaking (minor by default, patch when `reference.md` already promised the acceptance and the old refusal was the false positive); (b) behavior inside a space an explicit ruling already leaves unspecified is not contract (the scheduler's spawn-order scoping is the model) — movement inside it is patch-classifiable; (c) human-readable rendered text (failure lines, diagnostic prose, show output) carries no compat contract — only a diagnostic's code, class, and meaning, and the exit status, do.

### 2. The classification table

| Face | Change | Class | Machine test |
|---|---|---|---|
| language: grammar | a new production no valid old spelling loses (a new operator or contextual form) | additive (minor) | conformance and parse-fuzz legs green with no corpus edits; a corpus seed per landed form and the dict entry ride the landing (pitfalls discipline) |
| language: grammar | a new keyword or reserved word (retires previously-valid identifiers) | breaking (major) | previously-valid bindings refuse DS2005-class; the whole-corpus re-grep rides the landing |
| language: grammar | a production removed or re-spelled | breaking (major) | old-spelling corpus files convert to all-reject or change meaning |
| language: check | previously-accepted source now refuses (a new or changed checking outcome) | breaking (major) | exception: the fix clause (section 3) |
| language: check | previously-refused source now accepts | additive (minor); fix (patch) when `reference.md` already promised the acceptance | `regen_docs.py` diff plus the corpus leg flipping green |
| language: runtime | a previously-running program's answer, termination, or observable ordering changes | breaking (major) | exception: the fix clause; movement inside an already-unspecified space is patch |
| language: runtime | a new native/op row or newly reachable face | additive (minor) | `reference.md` regen shows pure additions |
| language: diagnostics | a new code minted, existing codes untouched | additive (minor) | `errors.md` regen pure additions; `check_error_code_coverage.py` green |
| language: diagnostics | a code retired, renumbered, or its class/meaning/firing conditions changed | breaking (major) | tooling and corpus pins match codes (the DS2014 retirement and the DS2037 double-mint renumber precedents) |
| language: diagnostics | rendered text or golden re-pin alone | fix (patch) | code and class unchanged |
| module format | a dsmod/dsi/bundle/artifact payload or version-byte bump | breaking (major) | the landing regenerates every checked-in artifact in the identity order and reruns both corpus generators (the never-panic and seed-is-a-module mirrors) in the same commit (testing-and-perf pitfalls discipline); readers refuse higher versions loudly (`Malformed`), never guess |
| module format | reader acceptance tightens (a previously-verifying artifact now refuses) | breaking (major) | the drift-gate red list |
| module format | reader acceptance widens | fix (patch) | no accepted input lost |
| module format | header/identity-fold composition changes that only re-key (`DS_BUILD_ID`, `artifact_identity`) | fix (patch) | every key re-derives; no accepted-set change |
| manifest | a new optional key or section; old manifests parse unchanged | additive (minor) | manifest corpus unchanged |
| manifest | a new required key, a removed or renamed key, or a changed field meaning | breaking (major) | manifest corpus rows convert |
| @std | a new member, module, or type | additive (minor) | `reference.md` regen pure additions; `STD_MEMBER_IDENTITY` moves with it |
| @std | a member's signature, return union, or failure-class set changes — adding an `io_err`/`net_err` member included | breaking (major) | exhaustive matchers gain arms; "width is free by set containment" covers call-site widening only, never exhaustive arms |
| @std | a member's observable behavior on valid input changes | breaking (major) | exception: the fix clause |
| @std | byte edits touching no declared surface | fix (patch) | the hash moves, the surface does not; a consumer repin is optional |
| CLI | a new subcommand or flag with defaults preserved | additive (minor) | |
| CLI | a subcommand or flag removed or renamed, a default changed, or the exit-status contract changed | breaking (major) | |
| CLI | human-readable output text changes | fix (patch) | no compat contract; codes and exit statuses are the contract |
| CLI | `ds fmt` canonical bytes change (a tree-wide reformat) | additive (minor) | the fmt idempotence and drift gates re-pin; fmt refusing previously-fmt-able input or emitting non-idempotent output is fix (patch) |
| CLI | `ds doc` / `ds info` rendered rows change | the underlying face's class (language/@std/diagnostics) | the dumper's bytes are `reference.md`/`errors.md`; the drift tests pin them |
| tool protocol | LSP: a new capability, method, or served diagnostic code | additive (minor) | `fuzz_lsp_frame` and the gate-lsp-repl-parity leg green |
| tool protocol | LSP: a capability removed, a response or diagnostic payload shape changed, URI/position conventions changed | breaking (major) | |
| tool protocol | vscode extension | not a language contract; the version seat rides the workspace version | fix/patch freely |
| tier face | tier selection (tier 1 vs tier 2, JIT presence) | not a consumer contract: a compiled-artifact consumer may rely on the format version byte, the content-hash pin, and the declared `.dsi` member surface — never on payload byte layout beyond the versioned grammar, `DS_BUILD_ID` stability across compilers, or which tier executes | tier-face changes are fix/patch unless the runtime row fires |

### 3. The fix clause

A change that moves a previously observable outcome classifies fix (patch), not breaking, iff both hold: (i) the old outcome contradicted an already-ruled, recorded contract — the landing cites the ruling (decision number or recorded text); (ii) the change restores exactly that ruled reading and nothing more. Everything else that moves an outcome is breaking.

### 4. The 1.0 bump checklist

Condition-only; no item carries a date; each is machine-verifiable on the release tree.

1. One version: every member manifest, the `Cargo.lock` member rows, `editors/vscode/package.json`, and `STD_PACKAGE_VERSION` read 1.0.0, and `python3 tools/check_release.py --tag v1.0.0` answers green (its self-test pins both answers).
2. The reseal chain byte-identical: `gen-std-identity`, then the bundle family (`gen-std-blob`, `gen-std-dsi`, `gen-ambient`, `gen-ambient-dsi`), then the dsmod pair (`gen-ambient-dsmod`, `gen-std-dsmod`) regenerate byte-identical to the checked-in artifacts except the version row; `python3 tools/regen_docs.py` leaves `reference.md` and `errors.md` byte-identical; the artifact drift pins green.
3. Workspace gates green: `cargo nextest run --workspace --all-features` zero failed (skips only the named wall-clock ignores); clippy `--workspace --all-targets --all-features -- -D warnings` under CI's run-time stable; `cargo fmt --all --check` under the pinned nightly; rustdoc `-D warnings`.
4. Tools gates green: comment refs (tier 1 zero, tier 2 budgets), decision count, error-code coverage, `check_release`, each tool's self-test.
5. Docs gates green: the tutorial fence gate (section-heading-keyed goldens), the corpus index, conformance-coverage; `ds fmt --check` over examples, kernels, and conformance; `benchmarks/run.sh check` and `selftest.sh`.
6. Corpus double tier green: the conformance gate green and the tier-2 corpus gate green (the byte-pinned run goldens under `--tier2` on the stencil-gated host); corpus counts re-measured on merged main.
7. Fuzz pipeline green: every `fuzz.yml` target leg green at its knob; the generators' census asserts green.
8. Panic census closed and re-run green: the census's named rg scan method re-run over the release tree reproduces the recorded verdict — class (b) input-reachable zero (census landed 2026-12-15, lane r19panic: 878 non-test explicit sites, (a) invariant 807, (c) debug_assert 71); every delta carries its own finding card.
9. Performance-gate failure semantics ruled: the pin-bake CI leg green at the final tree (`PIN_BAKE_REQUIRE=1`, pinned toolchain); the bench-wallclock-gate chain complete — ten green CI runs fix the runner noise band, thresholds tighten, a breach fails the job. Informational-only wallclock is not 1.0-eligible.
10. Release rehearsal green: a `release.yml` workflow_dispatch with `dry_run=true` over the release SHA compiles all eight triples and uploads the archives plus `SHA256SUMS` (the tagged tree is the one tree no other gate builds).
11. M9 faces closed: m9-docs-pass, m9-deferred-additive-triage, m9-fuzz-campaign-shrink, and m9-fuzz-corpus-balance done or parked on named trigger conditions; m9-optimization-queue filed; status.md's M9 row updated; implementation-plan's M9 acceptance verified.
12. This policy ruled: the author's ruling on this draft lands in design-decisions with a decision number before the v1.0.0 tag; the tag annotation carries the first compatibility face.

### 5. Transition semantics

0.x: tags cut at milestone doors only (the milestone card done, the door checks green — the release-020/040 pattern); x increments per tag; no 0.x.y exists (a failed tag is fixed and re-pushed, the v0.2.0 re-push precedent). A 0.x tag promises no compatibility — status.md's boundary row is the only statement — and a breaking landing needs only the standing discipline (the design-decisions ruling, the corpus and artifact re-pins in the same landing). This reconciles A3 with AGENTS 11: the tag is a named snapshot of a verification event, never a train, and rapid-break needs no version ceremony.

1.0: the checklist's green door cuts 1.0.0. If a milestone door passes while the checklist is incomplete, it cuts 0.(x+1).0 as usual; the checklist rides no version.

Post-1.0: fix-class landings accumulate to patch, additive to minor, breaking to major. The cut bumps once, by the highest class among the accumulated landings; a major tag may carry minor and fix content, never the reverse (high-class content in a low-class tag is a cut error). An additive landing whose follow-up needs a behavior change re-classifies by the table; it inherits nothing. No pre-release tags: the dry-run dispatch replaces rc builds, and the registry's pre-release grammar (ruled 2026-11-17) stays the user-package version grammar, never the repo tag's.

### 6. Who judges breaking

The table is the first word: the landing lane runs the operational test and records the class in the landing card. Machine lanes land additive and fix autonomously; a misclassification is corrected by the gates' red net (corpus, drift, fuzz) and the correction re-classifies. A landing the test reads breaking requires a decision-type card and the author's ruling before it merges, recorded in design-decisions with decision number and date, marked human-made. Pre-1.0 the standing rapid-break authority covers breaking (author rulings as today, no per-landing decision card).

### 7. The deprecation path inside bundle distribution

The consumer contract is the `(min ver, blake3-128 hash)` pin (H6); the hash is content identity, the version display metadata. A post-1.0 breaking @std change mints a new bundle identity; the old identity rides forever as a content-addressed entry the store/registry still resolves (content addressing does not forget), and it rides zero days as an accepted compiler spelling: no shims, no dual-spelling period, no deprecation-warning machinery (F9.5 rules migration machinery permanently rejected). Upgrade is the consumer's re-pin plus source fix; where the checker's existing machinery already names the retired spelling it does, nothing new is built. Announcement: a breaking landing's Conventional Commits subject carries `!` and its body a BREAKING CHANGE footer naming the policy row and the replacement spelling; the major tag's annotation assembles the compatibility face from those footers (one grep, not a generator). Evidence for the one gap: the last 200 subjects carry zero `!:` and zero BREAKING footers, while git log's requirement-ized first lines and the release cards' door records cover every other changelog duty — no changelog mechanism is warranted beyond the footer discipline.

### 8. Non-goals

- No timetable: the checklist is condition-only; no "before version X" statements anywhere (AGENTS 11).
- No release train: no cadence, no windows, no maintenance branches; tags cut at verification events.
- No changelog generator: the footer discipline plus the existing records suffice (evidence in section 7).
- No compat shims, dual spellings, or deprecation warnings (F9.5).
- No crate-API semver (publish=false ruled).
- No contract on human-readable text, already-unspecified spaces, or tier selection.

### 9. Tensions for the author's review

- T1 — A3's "semver from 1.0 on" read as feature scheduling would violate AGENTS 11. This draft fixes the reading: the policy classifies, never schedules; the checklist is a verification gate, not a milestone date. Confirm the reading.
- T2 — F9.5 ("pre-1.0, breaking installed-artifact identity is accepted and migration machinery is permanently rejected") versus this card's accept line "how long the old spelling rides". The draft rules: the old spelling rides forever as a content-addressed identity and zero days as a compiler-accepted spelling. A dual-spelling period would need an explicit partial reversal of F9.5 — the author's call.
- T3 — "semver after" binds the distribution faces, not the crates' Rust APIs; under crates-publish-policy (crates.io out, the installer-crate escape hatch) the alternative reading is incoherent. The draft fixes this reading; the escape hatch (a thin installer crate) would inherit the CLI face's contract, not crate APIs.
- T4 — the registry ruling grants pre-release and build-metadata grammar to package versions while repo tags stay plain X.Y.Z; no conflict, recorded to prevent misreading.
- T5 — the fix clause leans on "already-ruled contract" as recorded in design-decisions/status/pitfalls; the calibration example below shows the clause deciding a real case. If the author wants the clause to require a design-decisions decision number specifically, the NaN case still qualifies (the structural `==` ruling, 2026-11-14/2026-11-21); say so if the bar should be higher.

### 10. Calibration worked example (a pre-policy landing classified as if the policy were live)

dd68ca5ea, `fix(ds-comptime): a NaN answer refuses at the embed, and the pool spend saturates`. The operational test: a comptime call answering NaN previously compiled with canonical-quiet-NaN bits embedded; it now refuses with its own diagnostic — a checking outcome changed on previously-accepted source, reading breaking by the language:check row. The fix clause applies: (i) the old outcome contradicted the ruled structural `==` — bit-structural, NaN reflexive — because the embed carried bits the source cannot reproduce, so the same computation compared unequal to itself across comptime and run; (ii) the change restores exactly the ruled reading (finite answers keep their bits). Classification: fix (patch); the `Budgets::spend` saturation is an internal invariant repair, fix (patch); the landing's subject already reads fix. The first post-policy change rides the same procedure in its own landing card.

Policy draft landed in-body (operational test, 29-row classification table, fix clause, 12-item machine-verifiable 1.0 checklist, transition semantics, who-judges-breaking, bundle-distribution deprecation path, non-goals, five tensions T1-T5 for author review, calibration example dd68ca5ea). Machine-made, pending author review; the ruling itself is the accept hard condition, so the card stays open — next slice: the author's ruling pass over sections 1-10 (accept or edit per section, resolve T1-T5), then the ruling lands in design-decisions with a decision number before the v1.0.0 tag.
