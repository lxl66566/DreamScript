---
id: corpus-args-parse-cli
description: "Move the corpus's args-driven CLI onto @std args_parse: the spec-driven split never runs under the corpus gate, real_cli_tool.ds still hand-rolls it"
status: done
priority: 2
type: task
tags: [conformance, corpus, std]
assignee: r16corp
created_at: 2026-12-12T21:11:47.895508065Z
updated_at: 2026-12-12T21:34:05.993165425Z
done_at: 2026-12-12T21:34:05.993165425Z
---
# corpus-args-parse-cli

## Current state

The @std args_parse face (97179f22) is fixture-only. crates/ds-cli/tests/fixtures/args_face.ds pins every branch of the spec-driven split through `ds run` (bare and valued flags, single and double dash sharing a key, the `--` terminator, the last-wins repeat, the unknown flag answering args_err, beside the process's staged argv), gated by crates/ds-cli/tests/args_face.rs:38 and :74. The conformance corpus never runs it: real_cli_tool.ds — the corpus's own args-driven CLI — hand-rolls the split (parse_opts at :52, a while walk over dash words with its own unknown-flag exit at :75), and real_dir_sync.ds:396, real_build_script.ds:333 and real_format_convert.ds:583 take raw positional argv. `args_parse`, `parsed_args` and `args_err` have zero conformance hits, so every corpus golden exercises the hand-rolled walk, never the face.

## Next slice

Rework real_cli_tool.ds's option parsing onto args_parse, keeping the program's five-number record and the deterministic goldens. The gate stages argv through `--args=` (the existing rows at crates/ds-cli/tests/conformance.rs:1057-1113), so the run harness needs no new machinery — one unknown-flag golden row joins the existing four.

## Program sketch

```
fn main() -> () {
  const argv = args()
  if argv.len() == 0 { println(usage()); return }
  const cmd = argv.get(0)...
  match args_parse(argv.drop(1), ["top", "len", "format"]) {
    args_err { word } => { eprintln("wordtool: unknown flag '${word}'"); eprintln(usage()); exit(2) }
    parsed => {
      const top = parsed.flags.get("top").unwrap_or("10")
      ... freq_report / find_report / len_report read parsed.positional and parsed.flags ...
    }
  }
}
```

The parse consumes the tool's real flag spec: `--top=5` valued, `-t` short beside it, `--` before a literal-pattern needle, a repeated flag keeping its last value. Accept: the conformance gate runs args_parse under `ds run` with pinned stdout; no fixture changes; records-real-programs.md's wordtool row updated in the same landing.


## Landed (2026-12-13, lane r16-corpus, 61638c23, base 363008f3)

real_cli_tool.ds rides args_parse: opts_of folds the parsed flags into the tool record, dispatch keeps the subcommand faces. Honest deltas, noted in the golden update: the usage value-flag lines spell --min=N/--limit=N (the two-slot form no longer parses), the unknown-flag message quotes the word in the unknown-command style, and the freq leg stages --min=3. The freq/find answers stayed byte-identical; the golden grew 3 to 7 argv shapes (valued, repeat last-wins, find through `--` onto a dash-prefixed needle, unknown flag, malformed number, unknown command). records-real-programs.md wordtool row and program note updated. Flow-typing fact met at the migration: `if x is parse_err { diverge }` narrows the binder only without a trailing empty else arm — the else join re-widens.