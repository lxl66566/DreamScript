---
id: cliaudit3-error-format-parity
description: "Only ds check carries --error-format: every other verb renders its diagnostics human, and check's own usage refusals stay human in JSON mode"
status: done
priority: 2
type: decision
tags: [cli, audit-2026-12]
assignee: lane-errfmt
created_at: 2026-12-04T07:57:34.832149931Z
updated_at: 2026-12-04T14:47:11.306571Z
done_at: 2026-12-04T14:47:11.306571Z
---
Audited the machine-facing rendering surface: `--error-format=human|json` is a `CheckArgs`-local flag (`crates/ds-cli/src/check.rs`), so `ds run`, `ds build`, `ds save`, `ds bind`, `ds info` and `ds doc` answer every compile/manifest/resolution refusal through `render::human` (directly, or through `package::rendered_refusal`), and `ds check --error-format=json` still answers its own non-diagnostic refusals (a missing file, a directory target, a manifest read, an internal query failure bubbling through `main`'s `eprintln!("{error:#}")`) as plain text lines interleaved into an otherwise JSONL stderr.

Decision points: (a) one global `--error-format` on the `ds` root (every verb's diagnostic sink honours it) or a per-verb flag repeated; (b) one JSON refusal object for non-diagnostic failures (a `{"kind":"refusal","message":...}` line) versus leaving them human and documenting that the machine format covers diagnostics alone; (c) whether `ds test`, whose per-test fence re-prints the child's captured diagnostics on stdout, answers them the same way.

Whatever is ruled, the pin is one fixture per verb rendering a refusal in both formats, plus the usage-refusal leg (`ds check --error-format=json missing.ds`) so the split cannot drift back.

Landed (2026-12-04, lane-errfmt): the ruling. (a) `run`, `build`, `save`, `bind`, `info`, `doc`, and `check` flatten one shared `CompileArgs` (`crates/ds-cli/src/report.rs`) carrying `--error-format=human|json`; `ds test`, `ds repl`, `ds fmt`, and `ds dev` stay out and own their rendering. (b) One writer (`report`) renders diagnostics in either format and every non-diagnostic refusal as `{"kind":"refusal","message":...}`; `main` routes every error of a flag-carrying verb through it, and a refusal whose diagnostics are already rendered prints that JSONL/text alone. (c) A compile refusal's diagnostics render through the same writer, including the source pipeline's `reject`/`lower_error`, the manifest drift diagnostics, and the info/doc parse refusals. Pins (`crates/ds-cli/tests/error_format.rs`): one JSON refusal per compile-facing verb, `ds check --error-format=json <missing>`, byte-identical human output with and without the flag, a JSON compile diagnostic stream, and `ds test` refusing the flag at the usage gate. No residual.
