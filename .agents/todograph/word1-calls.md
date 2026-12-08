---
id: word1-calls
description: "Word-1 call lanes: calls, trap reports, chain rows, builtin native call-outs landed; generic-native re-entry stub, callable-word bodies, claiming faces remain"
status: in_progress
priority: 1
type: task
assignee: lane-word1-rentry
created_at: 2026-12-04T05:24:14.959241583Z
updated_at: 2026-12-07T20:39:09.896298806Z
---
# Word-1 calls: the writer's covered subset over plain intra-module calls

The H1.5 landing order's third step (the first x86-64 word-1 writer, 996d3dfa) refused every call; this lane grew the writer's subset to `Ins::Call` over a compiled callee in the same module.

## Landed 2026-12-04 (the call half)

- The 34th stencil `s_call` (crates/ds-jit/stencil/x86_64.c): the page-to-page plain call. Contract: the callee page answers with its entry pair standing (`r10` the answer word's address, `r11` its own scratch base), the caller's `ans` spills to the slot beside the answer word, and the restores ride the callee-left `r10` with writer-patched raw byte offsets (DSTOFF/BASE). A hole-immediate on the caller's base would fold with the region offset under gcc's constant algebra, which the extraction cannot patch — the spill-beside-answer design is load-bearing, not stylistic.
- `word1::compile_module` (crates/ds-jit/src/word1.rs): deterministic callees-first DFS over the module's static Uop-call edges; refusal propagates to callers; a call cycle refuses the whole cycle so the interpreter's stack limit still traps (a compiled cycle would grow the host stack unbounded).
- The loader seam compiles the module as one unit behind `Vm::enable_tier2`.
- Pins: page-to-page chain and refusal-propagation tier-pair legs (crates/ds-jit/tests/differential.rs), entry-flip and cycle pins (crates/ds-vm/tests/tier_switch.rs), writer-seam pins (crates/ds-jit/tests/word1.rs).

## Landed 2026-12-04 (the trap report path, the fourth chained remainder)

- The trap record: six words at every page's scratch-array base — kind code, trapping word's stream pc, trapping function's table index, the calling page's function index and call-site stream pc, and the callee base's offset a trapped take propagated from — one spelling across the stencil C, the writer, and the VM call seam through build.rs's generated header and trap module. The entry stencil clears the kind and the link; the eleven new stencils (checked add/sub/mul/div/mod, both shifts, f2i, the post-call take, the bare-return exit) ride the same two-arm indirect-jump shape `s_jmpif` verified: the trap arm writes the record and jumps to the page's own exit hole, the clean arm falls through an alt hole patched to the next pasted byte. The extraction (crates/ds-jit/build.rs) accepts a checked stencil's internal branches (targets must stay inside the bytes) and a shared record tail reached by internal direct jumps — that answers gcc's return duplication and CSE, which a convergent-arms shape would not.
- The CALL stencil's BASE immediate is written against the page's entry base, so the record words' shift counts into it while DSTOFF stays writer-relative; the post-call take copies a trapped callee's record verbatim, so the innermost position stands through a chain of pages.
- The newly covered op set: the checked i64 add/sub/mul (overflow), div/mod (zero divide, `MIN / -1`), both shifts (the 0..64 window), and the f64-to-i64 conversion (NaN, the 2^63 magnitudes) — the covered subset is no longer trap-free, and `Ins::Binary`/`Ins::Cvt` carry the stream pc. The H7 pc-to-span discipline holds: tier 1's fused load+arith pair attributes the trap to the arith word's own pc, and the page's record spells the same word; pinned.
- The seam and the drive: `word1::call` raises the record's trap with the trapping function and pc; the interpreter's CALL/CALLS sites push the callee's frame for the report (return pc the call site's own word), the tail sites reuse the closed frame the interpreted tail call would (metadata rewrite, tail chain grown, row rename).

## Landed 2026-12-04 (the chain rows, the fifth chained remainder)

- `Ins::Call` carries its stream pc (`crates/ds-jit/src/ssa.rs`, the lowering's `emit_call`), so a call boundary has a call site to record.
- The call boundary records: `s_call` writes the calling page's function index and call-site pc into the callee region's record words (own scaled hole roles `CALLER_FN`/`CALLER_PC`, since a constant index on a `&slots[M(...)]` pointer local folds into an immediate no role names), and `s_trap_take` records the callee base's word offset in its own record (`TRAP_LINK_SLOT`). The entry clears the link, which ends the walk at a page that trapped itself.
- The seam walks the links (`word1::chain_rows`) from the entered page outward and answers the chain with the trap report; `word1::report_frames` renders one frame per hop — the entered page at the interpreter's call site, each hop at its own call site in the page above, the innermost at the trap word. All frames share the version (intra-module links only).
- `StackState::push_report_chain` pushes the frames where tier 1's pushes would land, each hop's frame size and body length from its own layout, all-or-nothing on the value-stack limit; `StackState::enter_report_tail` renames the *reused* frame's callinfo entry (not the last one, which a pushed hop owns) to the tail callee, grows the tail chain once, then pushes the hops above it.
- Pins (crates/ds-jit/tests/differential.rs): the three-page chain leg compares the whole backtrace (plain entry), the three-page tail leg pins the reused frame's row plus the hop rows above it, and `the_report_degrades_to_the_caller_when_the_limit_refuses_it` pins the near-limit degradation (tier 1 refuses the callee's push, the compiled drive answers the caller's own call site). The former `tier_pair_chain_trap_keeps_the_innermost_position` elision leg is replaced by exact whole-backtrace equality.

## Landed 2026-12-04 (tag construction and the tag tests, the string/tag remainder's reachable half)

- The card's grouping was imprecise: the tag words need no fiber at all. `TagNew` writes the discriminant word and `TagTest`/`TagTestNot` compare it against the case's tag, all over the scratch array, so three straight-line stencils (`s_tag_new`, `s_tag_test`, `s_tag_test_not`) cover the whole tag face.
- The tag tests are the first stencils whose immediate is a comparison operand rather than a load: the extraction finds it because the magic exceeds imm32, so gcc materializes it with `movabs` (a `mov r64, imm64` the hole carrier) before the `cmp`/`sete` pair. A smaller immediate would encode as an imm32 the extraction cannot name, which is why the magic width is load-bearing.
- Pins: `tag_construction_and_tests_agree` (tier 1 against the SSA reader, both arms), `tier_pair_tag_construction_and_tests_answer_identically` (the switch-off drive and the flipped pages agree, the flip list pinned), and `a_tag_body_compiles_and_answers` (the writer's assembled tag body through the entry contract). The existing tier-pair degradation legs keep asserting the interpreted answer when a target ships no stencils.
- The remainder's heap half is not a stencil gap: see the chained remainders below.

## Landed 2026-12-04 (the page-level tail transfer)

- `CALLT` keeps its own fact through the lowering: `Ins::Call` carries a tail flag, and the writer's tail site is the page-level jump the card named. The page stages the arguments into its own parameter slots — for a callee of another function that is the same array position, since every page addresses `base + slot` and the trap record sits at that base — counts the hop into the frame's elision counter, and jumps into the callee's body past its entry stencil, leaving the entry pair standing (`r11` the shared scratch base, `r10` this page's own answer address). The callee's returns answer this page's caller, so a tail chain keeps one native frame whatever its hop count.
- The record never moved: a tail hop crosses no array base, so the trap record stays at the one shared base and the report's rows are one per plain hop. Each row's call-site word carries the frame's elision count in its high half, stamped by the call boundary before the callee's entry clears it; the count itself rides the entry's fifth SysV argument register (`r8`, since `rdx` divides and `rcx` shifts inside the pasted code), which the entry clears and a tail site increments. The seam unpacks the count per row and answers the trapping frame's own, so `report_frames`, `push_report_chain`, and `enter_report_tail` render tier 1's elision counts as well as its positions and frame identities.
- Cycle rule: a cycle of plain calls still refuses (a compiled cycle would ride the host stack), a cycle of distinct functions refuses even when every edge is a tail transfer (each hop would need the other page before either exists), and a self tail loop compiles — its hop shares the one frame and names no other page.
- Pins: `tier_pair_self_tail_recursion_answers_identically` (values over four counts, plus the SSA reader's answer for the same body), `tier_pair_self_tail_loop_runs_a_hundred_thousand_hops` (1e5 hops, both tier states), `a_self_tail_loop_answers_and_does_not_grow_the_host_stack` (the writer seam over 1e5 hops on a 128 KiB probe stack: a frame per hop could not fit), `tier_pair_self_tail_trap_counts_the_hops` (a loop that traps at its base case, elision count included), `tier_pair_interior_tail_hop_traps_identically` and `tier_pair_tail_entry_and_hop_trap_identically` (whole-backtrace equality through a reused frame), `a_refused_tail_shape_refuses_the_function` (a refused callee and a builtin row), and `a_mutual_tail_cycle_compiles_nothing`.
- The entry contract grew the counter argument (five SysV words, two of them unused): the page's entry clears it, so every entry site (the seam and the writer's own suite's probe) passes one. The stencil build rejects an elision-counter access outside the entry, the tail site, and the call boundary.
- Card word1-scratch-budget is untouched by this shape: the counter rides the entry ABI, not a record word, so `TRAP_WORDS` stays six and no page's scratch budget shrank.

## Chained remainders, in headroom order

- String and heap words: the KSTR hole patches to the owning fiber's `intern_borrow` call (the H1.5 invariant), so LoadStr needs a fiber-reachable patch source the page does not hold. This is a refs design, not a stencil: `LoadStr`'s dst is a Ref slot, which the writer's slot-kind gate refuses before the instruction, and `Ins::LoadStr` also drops the KSTR vs KSTR_BORROW claim fact the SSA reader never needed. Decision cards word1-fiber-route (the route and its contract) and word1-kstr-claim (the dropped claim fact) hold the options and the evidence; the writer keeps refusing until one is ruled.
- The RC words share that barrier: their src is a counted slot, and over a slot kind the current gate admits tier 1's `read_ref` traps `SlotTypeMismatch`, which the six-word trap record's four kind codes cannot carry, while over a Ref/Raw slot the slot-kind gate refuses first. Covering them needs the same refs design, not a new stencil.
- Native and generic callees from inside a page: a re-entry stub that constructs a tier-1 frame and bounces into the interpreter; also span-answer callees (CallSpan) and CALLS over a word no mint names.
- Callable-word bodies: the mint (LoadFunc) refuses, so a CALLS body refuses before its call shape matters.
- The record's six words cost every compiled page three scratch slots it did not spend before (`TRAP_WORDS` grew 3 to 6 against the fixed `SCRATCH_SLOTS` budget): a page that compiled before can now refuse with `Refused::ScratchOverflow`. No fixture moved, but the budget is the coverage boundary worth watching when the scratch map grows again.

## Seams the ruling should address

- The compiled-call chain rides the host's native stack with no per-entry limit; acyclicity bounds it, but the H1.5 text should state the host-stack budget for the whole-page tier (the seam already accepted this per entry).
- The stencil verifier trusts semantic facts it cannot check from bytes alone: that the callee leaves the entry pair standing at page exit, and that the record's kind codes agree with the seam's mapping. The shape checks pin the bytes; the tier-pair legs pin the semantics at runtime; a compiler that broke the invariant would degrade via the differential, not the extraction.
- The near-limit report degradation is pinned now: a compiled chain whose report frames the value stack cannot take drops them all and answers the caller's own position (tier 1 would have refused the push with StackOverflow before the callee ran); the trap kind diverges there by the compiled path's documented bypass of the per-entry limit, so the fallback names the same divergence the call-chain ruling accepted.

## Audit 2026-12-04 (the stencil verification pipeline)

Hardening landed, emitted semantics unchanged: the build validates its own manifest before compiling anything (unique names, known and unique operand roles per row, one target role per goto row, `EXIT` and `ALT` on a checked row, the trap record's slot indices and width, distinct nonzero kind codes), answers the operand roles from one table (`OPS`) that feeds the C header, the magic codes, and the hole encoding, refuses an internal branch that lands mid-instruction or past the pasted bytes, and refuses a hole whose 8-byte immediate escapes the pasted region (the writer patches the same offsets, so a hole past `len` would overwrite the next pasted stencil). The writer's trap choice now reads the manifest's own `CHECKED` row instead of a second hand list of trapping operations. Two pins hold the agreement: every manifest row is reached by the writer's structural pastes or its operation table, and every hole sits inside its pasted bytes.

Remainder:
- The extraction trusts three semantic facts no byte check can see: the callee page leaves the entry pair standing, the record's kind codes agree with the seam's mapping, and the `checked` flag's op set agrees with the tier-1 dispatch's trap set (the writer now derives its trap paste from that flag, so a wrong flag changes semantics rather than shapes).

## Landed 2026-12-04 (the audit remainders' role table and trap kind enum)

- The hole role table: `build.rs` emits a `Role` enum from the one `OPS` table and stamps each hole with its role, and `fill`/`paste_trap` look each value up by role instead of consuming slots and immediates in declaration order; a missing or unused role panics at splice time. The pasted bytes are unchanged: all 49 stencils' `len` and `bytes` compare equal before and after, and the ds-jit differential (44 legs) and writer (13 legs) pins stay green.
- The trap kind enum: the `TRAP_KINDS` rows generate a `TrapKind` enum plus `from_code`, the C header's `TRAP_K_*` defines derive from the variant names, and the VM seam maps every variant to its `Trap`, so a fifth kind fails the seam's build (probed: a `FifthProbe` row answered `E0004: non-exhaustive patterns: TrapKind::FifthProbe not covered`).
- The audit remainders' role table and trap kind enum landed above; the target gate closed in the note below; the extraction still trusts the entry-pair, kind-agreement, and checked-set semantics a byte check cannot see.

## Landed 2026-12-04 (the audit's target gate, single-sourced)

- One expression names the target: `build.rs` derives `attempt` from `CARGO_CFG_TARGET_ARCH`/`_OS`, emits `cargo:rustc-cfg=ds_jit_stencil_target` from it, and runs the extraction only when it holds, so the cfg that compiles `word1`'s page, table module, paste, and pins and the decision that ships the table are one fact. The crate reads the emitted cfg alone (no `target_arch`/`target_os` pair in its attributes), and `libc` moved to an unconditional dependency so `Cargo.toml` carries no third spelling of the target class.
- The disagreement is a compile error: `build.rs` also writes `word1_gate.rs` holding `STENCIL_TARGET` from the same `attempt`, and `word1.rs` asserts the cfg it compiled under against that constant (probed: an unconditionally emitted cfg over `attempt = false` answered `E0080: assertion failed: gate::STENCIL_TARGET`). The unit pin `the_gate_names_exactly_the_verified_target` holds the supported set to exactly x86-64 Linux (probed: `attempt = false` reds it), so widening the gate is a deliberate edit of the gate, the stencil source it verifies, and the pin together.
- The refused-target path keeps the H1.5 degradation and now compiles: `CompiledBody::code_ptr` and the `ssa` imports follow the emitted cfg, so a target the gate refuses builds the crate and refuses every function with `NoStencils`, and `the_report_degrades_to_the_caller_when_the_limit_refuses_it` returns early on `!available()` like the rest of the suite. Probed with `attempt = false`: the tables ship empty, `word1::available()` answers false, the writer (13 legs) and differential (44 legs) suites stay green, and the gate pin reds as designed. A rejected extraction still ships `AVAILABLE = false` behind the one warning the card word1-stencil-degrade holds open.
- Verified on the real gate: forced `touch crates/ds-jit/build.rs`, read `AVAILABLE = true`, `STENCIL_TARGET = true`, 49 table rows and no stencil-build warning; ds-jit's suites and ds-vm's `tier_switch` (7 legs) green; clippy `-D warnings` clean. `emit_table` emits the role rows byte-identically through `writeln!`, which also clears the current toolchain's `format_push_string`/`write_with_newline` pair on the build script.

Target gate follow-up (coordinator, round of 2026-12-04): the unconditional `libc` dependency made every non-Linux target warn `unused dependency` (`cargo::unused_dependencies`), which CI's off-Linux clippy arms turn red under `-D warnings`, so the page's syscall crate keeps Cargo's own target predicate. The two spellings stay held together by the compile-time assertion and by the missing dependency failing to compile when the gate alone grows an arch.
## Coordinator reconciliation, 2026-12-08 (machine)

The body's chained remainders are stale against the landed call-out seam. Landed since the last body note: the fiber-route ruling (word1-fiber-route done 2026-12-06) and the call-out shim family — covered builtin native calls over a per-row call-out shim (dc5ff5b3), span call-outs over hooked list-store pushes (9590ef88), the mutation-row call-out firing the elision trigger (839388ef), its count-door pin (149ba09b).

Remaining faces, reframed against the writer's refusal set today:
- Generic natives: `Callee::GenericNative` refuses — the re-entry stub (construct a tier-1 frame, bounce into the interpreter) is the next well-defined slice.
- Callable-word bodies: the LoadFunc mint refuses, so a CALLS body refuses before its call shape matters.
- Claiming loads: `Refused::ClaimedLoad` stands; the claim faces would join the context word (word1-kstr-claim's scope).
- Ref/Raw slot kinds: `Refused::SlotKind` stands; staging-count faces are the gate.
- Answer shapes: `RetSpan`/`Halt` terms refuse (`Refused::AnswerShape`).
- Scratch budget: unchanged watch item; the ctx word and call-out staging spent part of the headroom.
