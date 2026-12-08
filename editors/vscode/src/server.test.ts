import {
  mkdtempSync,
  mkdirSync,
  rmSync,
  chmodSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';

import { afterAll, describe, expect, it } from 'vitest';

import {
  configuredServer,
  findOnPath,
  resolveServer,
  serverLaunch,
} from './server';

const dirs: string[] = [];

function tempDir(): string {
  const dir = mkdtempSync(join(tmpdir(), 'ds-vscode-'));
  dirs.push(dir);
  return dir;
}

afterAll(() => {
  for (const dir of dirs) {
    rmSync(dir, { force: true, recursive: true });
  }
});

function executable(name: string, dir: string): string {
  const file = join(dir, name);
  mkdirSync(dir, { recursive: true });
  writeFileSync(file, '');
  chmodSync(file, 0o755);
  return file;
}

describe('configuredServer', () => {
  it('defaults to ds and trims whitespace', () => {
    expect(configuredServer(undefined)).toBe('ds');
    expect(configuredServer('   ')).toBe('ds');
    expect(configuredServer(' /x/ds ')).toBe('/x/ds');
  });
});

describe('findOnPath', () => {
  it('resolves the first PATH entry holding the executable', () => {
    const empty = tempDir();
    const hit = tempDir();
    executable('ds', hit);
    const found = findOnPath('ds', [empty, hit].join(':'), undefined, 'linux');
    expect(found).toBeTruthy();
    expect(found && basename(found)).toBe('ds');
  });

  it('answers nothing when no entry holds it', () => {
    const empty = tempDir();
    expect(findOnPath('ds', empty, undefined, 'linux')).toBeUndefined();
    expect(findOnPath('ds', undefined, undefined, 'linux')).toBeUndefined();
  });

  it('probes PATHEXT extensions on Windows and falls back to the bare name', () => {
    const dir = tempDir();
    writeFileSync(join(dir, 'ds.exe'), '');
    const path = dir + ';C:\\missing';
    expect(findOnPath('ds', path, '.com;.exe', 'win32')).toBe(
      join(dir, 'ds.exe'),
    );
    writeFileSync(join(dir, 'ds'), '');
    expect(findOnPath('ds', path, '.com', 'win32')).toBe(join(dir, 'ds'));
  });
});

describe('serverLaunch', () => {
  // The description the extension hands the language client, built from the
  // default plain-name resolution.
  const description = serverLaunch(
    resolveServer('ds', { PATH: '' }, 'linux', undefined),
  );

  it('names the command and its arguments alone, with no transport', () => {
    expect(description).toStrictEqual({
      args: ['lsp'],
      command: 'ds',
    });
  });

  it('carries no transport field, so the client appends no flag', () => {
    // The language client appends `--stdio` exactly when the description
    // names the stdio transport; `ds lsp` refuses that flag, so the
    // field's absence is load-bearing and pinned as such.
    expect('transport' in description).toBe(false);
    expect(Object.keys(description).toSorted()).toStrictEqual([
      'args',
      'command',
    ]);
  });

  it('spawns the bare argv, command then arguments, nothing appended', () => {
    expect([description.command, ...description.args]).toStrictEqual([
      'ds',
      'lsp',
    ]);
  });
});

describe('resolveServer', () => {
  it('keeps a plain name and reports whether PATH holds it', () => {
    const hit = tempDir();
    const empty = tempDir();
    expect(resolveServer('ds', { PATH: empty }, 'linux', undefined)).toEqual({
      args: ['lsp'],
      command: 'ds',
      found: false,
    });
    expect(
      resolveServer('my-ds', { PATH: hit }, 'linux', undefined).found,
    ).toBe(false);
    executable('my-ds', hit);
    expect(resolveServer('my-ds', { PATH: hit }, 'linux', undefined)).toEqual({
      args: ['lsp'],
      command: 'my-ds',
      found: true,
    });
  });

  it('uses an explicit path as-is and checks it in place', () => {
    const dir = tempDir();
    const file = executable('ds', dir);
    expect(resolveServer(file, {}, 'linux', undefined)).toEqual({
      args: ['lsp'],
      command: file,
      found: true,
    });
    const missing = join(dir, 'missing-ds');
    expect(resolveServer(missing, {}, 'linux', undefined)).toEqual({
      args: ['lsp'],
      command: missing,
      found: false,
    });
  });

  it('joins a relative path onto the workspace folder it will spawn in', () => {
    const dir = tempDir();
    const missing = resolveServer('./bin/ds', {}, 'linux', dir);
    expect(missing.command).toBe(join(dir, 'bin/ds'));
    expect(missing.found).toBe(false);
    executable('ds', join(dir, 'bin'));
    expect(resolveServer('./bin/ds', {}, 'linux', dir)).toEqual({
      args: ['lsp'],
      command: join(dir, 'bin/ds'),
      found: true,
    });
  });

  it('leaves a relative spelling alone when no workspace folder is open', () => {
    expect(resolveServer('bin/ds', {}, 'linux', undefined)).toEqual({
      args: ['lsp'],
      command: 'bin/ds',
      found: false,
    });
  });

  it('does not fold an absolute path or a tilde spelling into the folder', () => {
    const dir = tempDir();
    const absolute = join(dir, 'elsewhere', 'ds');
    expect(resolveServer(absolute, {}, 'linux', dir).command).toBe(absolute);
    expect(resolveServer('~/bin/ds', {}, 'linux', dir).command).toBe(
      '~/bin/ds',
    );
  });
});
