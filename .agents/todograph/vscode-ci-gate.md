---
id: vscode-ci-gate
description: The editors/vscode pnpm verify chain (fmt, lint, tsc, vitest) has no CI job, so an extension break lands silently; decide the gate and its pnpm install shape
status: done
priority: 3
type: task
tags: [ci, vscode, tooling]
created_at: 2026-12-03T06:40:00.000000000Z
updated_at: 2026-12-03T07:05:00.000000000Z
done_at: 2026-12-03T07:05:00.000000000Z
---
`editors/vscode/package.json` defines a full verification chain (`verify` = `fmt:check` + `lint` + `check` + `test`, i.e. oxfmt, oxlint+eslint, tsc, vitest) beside the esbuild bundle and the vsce-pnpm packaging, but no workflow runs it: `rg 'pnpm|vscode|editors' .github/` is empty, and the extension sits outside the Cargo workspace, so the workspace gates never touch it. An edit to `src/`, the grammar, or the LSP client can break the extension or its tests with no signal.

The fix is one CI job in `.github/workflows/ci.yml` (a second workflow file sharing a name would share the concurrency group): checkout, a node setup, `pnpm/action-setup` pinned to the `packageManager` version, `pnpm install --frozen-lockfile` in `editors/vscode`, `pnpm verify`, with a timeout. The lockfile is pnpm 12's two-document form, so the pnpm action version must match `packageManager`. Decide whether the job runs on every PR or only paths-filtered to `editors/vscode/**` (the latter needs a paths filter that cannot orphan the check).

Landed 2026-12-03: the `vscode` job in `.github/workflows/ci.yml` (15 min, `contents: read` plus `pull-requests: read` for the filter's API read), checkout, `dorny/paths-filter@v4` gating its own steps on `editors/vscode/**` — the job stays on every PR, so the check never disappears — `pnpm/action-setup@v4` at `12.23.0` (the `packageManager` pin), `actions/setup-node@v4` at node 24, then `pnpm install --frozen-lockfile` and `pnpm verify` in `editors/vscode`. Verified locally under corepack's pnpm 12.23.0 and node 24.21.0: the frozen install and the full verify chain (oxfmt, oxlint+eslint, tsc, vitest 16 tests) green; the workflow's YAML parses and the job's steps are the ones run locally.
