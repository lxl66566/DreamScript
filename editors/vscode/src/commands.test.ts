import { describe, expect, it } from 'vitest';

import { quote, terminalLine } from './commands';

describe('quote', () => {
  it('passes plain words through untouched', () => {
    expect(quote('ds')).toBe('ds');
    expect(quote('/usr/local/bin/ds')).toBe('/usr/local/bin/ds');
  });

  it('wraps arguments with spaces and doubles embedded quotes', () => {
    expect(quote('/opt/my ds/ds')).toBe('"/opt/my ds/ds"');
    expect(quote('a"b')).toBe('"a""b"');
    expect(quote('')).toBe('""');
  });
});

describe('terminalLine', () => {
  it('joins the server and the subcommand parts', () => {
    expect(terminalLine('ds', ['repl'])).toBe('ds repl');
    expect(terminalLine('ds', ['run', '/tmp/hello.ds'])).toBe(
      'ds run /tmp/hello.ds',
    );
  });

  it('quotes each part as needed', () => {
    expect(terminalLine('/opt/my ds/ds', ['run', '/tmp/a b/hello.ds'])).toBe(
      '"/opt/my ds/ds" run "/tmp/a b/hello.ds"',
    );
  });
});
