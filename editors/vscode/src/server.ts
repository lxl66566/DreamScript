// Server-path resolution: pure Node logic, kept free of vscode imports so
// tests run without an extension host.

import { accessSync, constants } from 'node:fs';
import { isAbsolute, join } from 'node:path';

export const DEFAULT_SERVER = 'ds';

/** The subcommand that serves the language protocol on stdio. */
const LSP_ARGS: readonly string[] = ['lsp'];

export interface ResolvedServer {
  /** The arguments that start the language server on stdio. */
  args: readonly string[];
  /** The binary handed to the language client and the terminal. */
  command: string;
  /** Whether the command resolves to a file right now. */
  found: boolean;
}

/** The configured `dreamscript.serverPath`, trimmed, with `ds` as default. */
export function configuredServer(configured: string | undefined): string {
  const value = configured?.trim();
  if (value) {
    return value;
  }
  return DEFAULT_SERVER;
}

/**
 * The first `PATH` entry holding `name` as an executable file, or `undefined`.
 *
 * On Windows each entry is probed under every `PATHEXT` extension (the bare
 * name last), matching how the shell would resolve it.
 */
export function findOnPath(
  name: string,
  pathEnv: string | undefined,
  pathExt: string | undefined,
  platform: NodeJS.Platform,
): string | undefined {
  if (!pathEnv) return undefined;
  // The separator follows the target platform, while `join` stays the host's:
  // the extension host always runs the target platform's code paths, and the
  // split alone is what tests exercise cross-host.
  const separator = platform === 'win32' ? ';' : ':';
  for (const dir of pathEnv.split(separator)) {
    if (!dir) continue;
    const base = join(dir, name);
    const candidates =
      platform === 'win32'
        ? (pathExt ?? '.COM;.EXE;.BAT;.CMD')
            .split(';')
            .map(ext => base + ext)
            .concat(base)
        : [base];
    const hit = candidates.find(candidate => isRunnable(candidate, platform));
    if (hit) return hit;
  }
  return undefined;
}

/**
 * Resolves the configured server spelling: a plain name stays a command
 * (the OS resolves it on spawn) and its existence is checked on `PATH`; an
 * explicit path is checked where it lands — an absolute path in place, a
 * relative path joined onto `workspaceFolder`, the directory the language
 * client's spawn falls back to for its working directory, so the check and
 * the eventual spawn read one file. A `~` spelling has no workspace-relative
 * meaning and is still used as-is. The launch arguments ride the answer, so
 * a caller cannot spawn the binary bare.
 */
export function resolveServer(
  configured: string | undefined,
  env: NodeJS.ProcessEnv,
  platform: NodeJS.Platform,
  workspaceFolder: string | undefined,
): ResolvedServer {
  const command = configuredServer(configured);
  if (isPlainName(command)) {
    const found =
      findOnPath(
        command,
        env.PATH,
        platform === 'win32' ? env.PATHEXT : undefined,
        platform,
      ) !== undefined;
    return { args: LSP_ARGS, command, found };
  }
  const path =
    workspaceFolder === undefined ||
    isAbsolute(command) ||
    command.startsWith('~')
      ? command
      : join(workspaceFolder, command);
  return { args: LSP_ARGS, command: path, found: isRunnable(path, platform) };
}

/**
 * The language client's server description: the resolved command and its
 * launch args. The client spawns an executable on stdio when no transport is
 * named; naming stdio instead appends a `--stdio` flag `ds lsp` does not take.
 */
export function serverLaunch(server: ResolvedServer): {
  args: string[];
  command: string;
} {
  return { args: [...server.args], command: server.command };
}

/** A name without separators resolves through `PATH`; anything else is a path. */
function isPlainName(path: string): boolean {
  const separator = path.includes('/') || path.includes('\\');
  return !isAbsolute(path) && !separator && !path.startsWith('~');
}

/**
 * Whether `path` exists (and is executable where the notion exists).
 */
function isRunnable(path: string, platform: NodeJS.Platform): boolean {
  try {
    accessSync(path, platform === 'win32' ? constants.F_OK : constants.X_OK);
    return true;
  } catch {
    return false;
  }
}
