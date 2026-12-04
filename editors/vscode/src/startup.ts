// First-start supervision: pure logic, kept free of vscode imports so tests
// run without an extension host.

/** How long a start may stay silent before the user is told about it. */
export const START_TIMEOUT_MS = 10_000;

/** The language client surface this module supervises. */
export interface Startable {
  start(): Promise<void>;
}

export interface StartupOptions {
  /** The spawned command line, named in every report. */
  launch: string;
  /** The output channel collecting the client's logs, named in every report. */
  outputChannel: string;
  /** Receives the first actionable message: a hang or a rejection. */
  report(message: string): void;
  /** How long a silent start may run before it is reported. */
  timeoutMs: number;
}

/** The report for a start whose promise rejected. */
export function failureMessage(
  launch: string,
  outputChannel: string,
  error: unknown,
): string {
  return `DreamScript: '${launch}' failed to start: ${String(error)}. Check dreamscript.serverPath and see the '${outputChannel}' output channel.`;
}

/** The report for a start that never answered initialize. */
export function hangMessage(
  launch: string,
  outputChannel: string,
  timeoutMs: number,
): string {
  const seconds = timeoutMs / 1000;
  return `DreamScript: '${launch}' did not answer initialize within ${String(seconds)}s. Check dreamscript.serverPath and see the '${outputChannel}' output channel, then reload the window.`;
}

/**
 * Starts `client` and reports the first failure: a rejection, or a start still
 * pending at `timeoutMs`. A timed-out client is left pending, so its own
 * restart contract keeps owning it.
 */
export function startClient(client: Startable, options: StartupOptions): void {
  let reported = false;
  const report = (message: string): void => {
    if (reported) return;
    reported = true;
    options.report(message);
  };
  const timer = setTimeout(() => {
    report(
      hangMessage(options.launch, options.outputChannel, options.timeoutMs),
    );
  }, options.timeoutMs);
  client.start().then(
    () => {
      clearTimeout(timer);
    },
    (error: unknown) => {
      clearTimeout(timer);
      report(failureMessage(options.launch, options.outputChannel, error));
    },
  );
}
