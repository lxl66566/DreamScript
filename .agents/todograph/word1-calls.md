---
id: word1-calls
description: "The word-1 writer's call and trap lanes: intra-module calls, the trap report path, and the chain rows landed; the chained remainders recorded"
status: open
priority: 1
type: task
created_at: 2026-12-04T05:24:14.959241583Z
updated_at: 2026-12-04T08:49:42.863926798Z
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

## Chained remainders, in headroom order

- String and heap words: the KSTR hole patches to the owning fiber's `intern_borrow` call (the H1.5 invariant), so LoadStr needs a fiber-reachable patch source the page does not hold. This is a refs design, not a stencil: `LoadStr`'s dst is a Ref slot, which the writer's slot-kind gate refuses before the instruction, and `Ins::LoadStr` also drops the KSTR vs KSTR_BORROW claim fact the SSA reader never needed. Decision cards word1-fiber-route (the route and its contract) and word1-kstr-claim (the dropped claim fact) hold the options and the evidence; the writer keeps refusing until one is ruled.
- The RC words share that barrier: their src is a counted slot, and over a slot kind the current gate admits tier 1's `read_ref` traps `SlotTypeMismatch`, which the six-word trap record's four kind codes cannot carry, while over a Ref/Raw slot the slot-kind gate refuses first. Covering them needs the same refs design, not a new stencil.
- Native and generic callees from inside a page: a re-entry stub that constructs a tier-1 frame and bounces into the interpreter; also span-answer callees (CallSpan) and CALLS over a word no mint names.
- Callable-word bodies: the mint (LoadFunc) refuses, so a CALLS body refuses before its call shape matters.
- Tail-call frame reuse inside pages: CALLT lowers to the plain call, so a tail chain costs one native frame per hop; the page-level jump-with-restaged-args shape is a later optimization.
- The record's six words cost every compiled page three scratch slots it did not spend before (`TRAP_WORDS` grew 3 to 6 against the fixed `SCRATCH_SLOTS` budget): a page that compiled before can now refuse with `Refused::ScratchOverflow`. No fixture moved, but the budget is the coverage boundary worth watching when the scratch map grows again.

## Seams the ruling should address

- The compiled-call chain rides the host's native stack with no per-entry limit; acyclicity bounds it, but the H1.5 text should state the host-stack budget for the whole-page tier (the seam already accepted this per entry).
- The stencil verifier trusts semantic facts it cannot check from bytes alone: that the callee leaves the entry pair standing at page exit, and that the record's kind codes agree with the seam's mapping. The shape checks pin the bytes; the tier-pair legs pin the semantics at runtime; a compiler that broke the invariant would degrade via the differential, not the extraction.
- The near-limit report degradation is pinned now: a compiled chain whose report frames the value stack cannot take drops them all and answers the caller's own position (tier 1 would have refused the push with StackOverflow before the callee ran); the trap kind diverges there by the compiled path's documented bypass of the per-entry limit, so the fallback names the same divergence the call-chain ruling accepted.

## Audit 2026-12-04 (the stencil verification pipeline)

Hardening landed, emitted semantics unchanged: the build validates its own manifest before compiling anything (unique names, known and unique operand roles per row, one target role per goto row, `EXIT` and `ALT` on a checked row, the trap record's slot indices and width, distinct nonzero kind codes), answers the operand roles from one table (`OPS`) that feeds the C header, the magic codes, and the hole encoding, refuses an internal branch that lands mid-instruction or past the pasted bytes, and refuses a hole whose 8-byte immediate escapes the pasted region (the writer patches the same offsets, so a hole past `len` would overwrite the next pasted stencil). The writer's trap choice now reads the manifest's own `CHECKED` row instead of a second hand list of trapping operations. Two pins hold the agreement: every manifest row is reached by the writer's structural pastes or its operation table, and every hole sits inside its pasted bytes.

Remainders, in headroom order:
- The paste's operand order is positional: `fill` and `paste_trap` consume slots and immediates in the manifest's `ops` declaration order within each kind class, so swapping two roles of the same kind (`CALLER_FN`/`CALLER_PC`, `DST`/`LHS`) patches the wrong values with no build failure and no pin covering it. A table carrying each hole's role name, and a paste that looks up by role, retires the coupling; it rewrites `Hole`, `fill`, `paste_trap`, and every call site.
- `build.rs`'s target gate (`CARGO_CFG_TARGET_ARCH`/`_OS`) and the crate's `cfg(all(target_arch = "x86_64", target_os = "linux"))` attributes are two spellings of one fact: adding an arch to the writer without the build (or the reverse) answers `available()` false and silently falls back to tier 1.
- The trap kind codes are single-sourced between the stencil C and the generated Rust module, and the VM seam maps them by name behind a wildcard arm (`_ => unreachable!`). A fifth kind code added to the manifest is a runtime panic on the trap edge, not a compile error; a generated enum with an exhaustive conversion would make the seam's map total at compile time.
- The extraction trusts three semantic facts no byte check can see: the callee page leaves the entry pair standing, the record's kind codes agree with the seam's mapping, and the `checked` flag's op set agrees with the tier-1 dispatch's trap set (the writer now derives its trap paste from that flag, so a wrong flag changes semantics rather than shapes).
