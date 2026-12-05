// Terminal-line construction: pure Node logic, kept free of vscode imports
// so tests run without an extension host.

/** The terminal parts of one `ds dev` invocation: the hot loop on. */
export function devParts(file: string): readonly string[] {
  return ['dev', '--hot', file];
}

/**
 * Quotes one argument for the integrated terminal's default shell. Both cmd
 * and POSIX shells accept double quotes; an embedded double quote is doubled
 * (cmd semantics — a legal POSIX filename cannot contain one on Windows, and
 * a double quote in a path is pathological elsewhere).
 */
export function quote(arg: string): string {
  if (arg === '') return '""';
  return /[\s"]/.test(arg) ? `"${arg.replaceAll('"', '""')}"` : arg;
}

/** The terminal line `server parts...`, each part quoted as needed. */
export function terminalLine(server: string, parts: readonly string[]): string {
  return [server, ...parts].map(quote).join(' ');
}
