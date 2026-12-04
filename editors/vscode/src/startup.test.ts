import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import {
  START_TIMEOUT_MS,
  failureMessage,
  hangMessage,
  startClient,
  type Startable,
} from './startup';

interface Recorder {
  calls: string[];
  report: (message: string) => void;
}

function recorder(): Recorder {
  const calls: string[] = [];
  return {
    calls,
    report: message => {
      calls.push(message);
    },
  };
}

function silentClient(): Startable {
  return { start: () => new Promise<void>(() => {}) };
}

const launch = '/opt/my ds/ds lsp';
const outputChannel = 'DreamScript';

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
});

describe('startClient', () => {
  it('reports a start that never answers initialize, naming the command and channel', () => {
    const sink = recorder();
    startClient(silentClient(), {
      launch,
      outputChannel,
      report: sink.report,
      timeoutMs: START_TIMEOUT_MS,
    });

    vi.advanceTimersByTime(START_TIMEOUT_MS - 1);
    expect(sink.calls).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(sink.calls).toEqual([
      hangMessage(launch, outputChannel, START_TIMEOUT_MS),
    ]);
  });

  it('clears the bound once the start resolves', async () => {
    const sink = recorder();
    startClient(
      { start: () => Promise.resolve() },
      {
        launch,
        outputChannel,
        report: sink.report,
        timeoutMs: START_TIMEOUT_MS,
      },
    );

    await vi.advanceTimersByTimeAsync(START_TIMEOUT_MS * 2);
    expect(sink.calls).toEqual([]);
  });

  it('reports a rejected start with the underlying failure', async () => {
    const sink = recorder();
    const error = new Error('spawn ds ENOENT');
    startClient(
      { start: () => Promise.reject(error) },
      {
        launch,
        outputChannel,
        report: sink.report,
        timeoutMs: START_TIMEOUT_MS,
      },
    );

    await vi.advanceTimersByTimeAsync(0);
    expect(sink.calls).toEqual([failureMessage(launch, outputChannel, error)]);
    await vi.advanceTimersByTimeAsync(START_TIMEOUT_MS);
    expect(sink.calls).toHaveLength(1);
  });

  it('does not report twice when the start rejects after the bound', async () => {
    const sink = recorder();
    const late: Startable = {
      start: () =>
        new Promise<void>((_, reject) => {
          setTimeout(() => {
            reject(new Error('late'));
          }, START_TIMEOUT_MS + 1);
        }),
    };
    startClient(late, {
      launch,
      outputChannel,
      report: sink.report,
      timeoutMs: START_TIMEOUT_MS,
    });

    vi.advanceTimersByTime(START_TIMEOUT_MS);
    expect(sink.calls).toEqual([
      hangMessage(launch, outputChannel, START_TIMEOUT_MS),
    ]);
    await vi.advanceTimersByTimeAsync(1);
    expect(sink.calls).toHaveLength(1);
  });
});
