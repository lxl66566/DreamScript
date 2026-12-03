---
id: a3-lsp-frame-decode-death
description: a malformed JSON-RPC frame (non-JSON or invalid UTF-8 body) ends ds lsp with a clean exit instead of a -32700 reply; tower-lsp seam
status: open
priority: 3
type: task
tags: [lsp, audit-a3]
created_at: 2026-12-02T21:17:38.737922025Z
updated_at: 2026-12-02T21:17:38.737922025Z
---
Current state (main tip 1c29f61c, audit lane a3, 2026-12-03). A malformed JSON-RPC frame on `ds lsp` stdio — a non-JSON body, or a body with invalid UTF-8 (a lone surrogate escaped by a client, truncated multibyte) — ends the whole server session: process exits rc 0, no `-32700` parse-error reply, every open document's session state dies with it. Valid-but-hostile content inside proper frames is fine (bad params answer -32602, unknown methods -32601, unknown URIs answer empty); only frame-level decode failures kill the session.

Repro: frame `{"jsonrpc":"2.0","method":"textDocument/didChange",...}` whose text carries a lone surrogate (UTF-8 surrogatepass bytes), or the body `{not json`, at a running server; the next write hits a broken pipe and the process has exited 0. Observed over the stdio wire with the built debug binary; tower-lsp owns the transport loop, so this is a framework seam, not a ds-lsp panic (the worker's `guarded` dispatch never sees it).

Severity honest: editors never send invalid UTF-8 on stdio, and a clean exit is not a crash; but any client-side encoder bug today reads as "the language server died" with no diagnostic. Everything inside the worker layer proved robust (20k-line files 2.8s open, 40-edit bursts coalesce, 60-deep parens publish DS1009, out-of-range positions, empty/whitespace churn, rename refusals for empty and keyword names).

Next slice: check tower-lsp's error policy for a deserialize-failure hook (an error reply and continue, or at least a stderr note before exit); if the framework offers none, note the boundary in the LSP docs and leave it.
