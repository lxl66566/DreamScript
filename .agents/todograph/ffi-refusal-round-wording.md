---
id: ffi-refusal-round-wording
description: ds-ffi's refusal detail strings still narrate project rounds ("this round reads the 64-bit class") beside the reworded Mach-O header
status: done
priority: 3
type: task
tags: [ffi, wording]
assignee: lane-diag-voice
created_at: 2026-12-05T17:39:41Z
updated_at: 2026-12-05T22:34:51.14375854Z
done_at: 2026-12-05T22:34:51.14375854Z
---

Landed (machine ruling 2026-12-06, lane/diag-voice): refusal texts describe the current behavior only. Every ds-ffi refusal detail now states what the reader reads: the two ELF legs (`the reader reads ELF64 alone`, `the reader reads little-endian alone`), the four Mach-O shape details (`the reader reads the 64-bit class`, `the reader reads little-endian`, `the reader reads the 64-bit little-endian class`, `the reader reads one thin image`), and the magic-table comment beside them. The one exact-string pin (exports_malformed's big-endian ELF64 detail) moved with the text and the test dropped its own round name; the Mach-O magic leg matches structurally and stands. No behavior change; ds-ffi 42/42 and the ds-cli bind legs pass.

The `ExportError::MachOUnsupported` header string was reworded to "an unsupported Mach-O shape: {detail}" so the rendered refusal describes what the reader refuses, but the detail payloads it carries still narrate project phases: `crates/ds-ffi/src/exports.rs` spells "a 32-bit Mach-O image refuses: this round reads the 64-bit class", "a big-endian Mach-O image refuses: this round reads little-endian", the big-endian 32-bit pair, and the two universal-container details the same way, and the ELF legs answer in kind ("a 32-bit ELF library refuses: this round reads ELF64 alone", the big-endian ELF64 malformed detail). The comment-reference gate cannot see them: they are string literals, out of the scanner's reach by design, so no budget pins their removal.

Slice: reword each detail to state the supported shape ("the reader reads the 64-bit little-endian class alone", "the reader reads one thin image") in the same change that touches `enumerate`'s magic table, so the Mach-O and ELF refusal tests that match the details structurally keep passing; the messages are user-facing (`ds bind`'s report), so the reword lands as its own fix(ffi) commit with no behavior change.
