// Real TextMate tokenization of the fallback grammar through the vscode
// oniguruma engine — the same engine VS Code runs — pinning the tiers the
// semantic server replaces when it is absent.
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

import { beforeAll, describe, expect, it } from 'vitest';
import {
  createOnigScanner,
  createOnigString,
  loadWASM,
} from 'vscode-oniguruma';
import { Registry, type IRawGrammar, type StateStack } from 'vscode-textmate';

const SAMPLE = [
  'struct point {',
  '  x: int',
  '}',
  'fn main() -> () {',
  '  const p = point { x: 1 }',
  '  const n = p.x',
  '  var xs = list[int]()',
  '  xs.push(1)',
  '  const s = "n: ${xs.len()} tail $n end"',
  '}',
  '',
].join('\n');

const registry = new Registry({
  loadGrammar: async (): Promise<IRawGrammar> =>
    JSON.parse(
      readFileSync(
        new URL('../syntaxes/dreamscript.tmLanguage.json', import.meta.url),
        'utf8',
      ),
    ) as IRawGrammar,
  onigLib: Promise.resolve(
    loadWASM(
      readFileSync(
        fileURLToPath(
          import.meta.resolve('vscode-oniguruma/release/onig.wasm'),
        ),
      ),
    ).then(() => ({ createOnigScanner, createOnigString })),
  ),
});

interface Token {
  scopes: string[];
  text: string;
}

let grammar: NonNullable<Awaited<ReturnType<typeof registry.loadGrammar>>>;
const tokens: Token[] = [];

beforeAll(async () => {
  grammar = (await registry.loadGrammar('source.ds'))!;
  for (const token of tokenize(SAMPLE)) {
    tokens.push(token);
  }
});

function expectScope(
  haystack: readonly Token[],
  needle: string,
  scope: string,
): void {
  const stacks = scopesOf(haystack, needle);
  expect(
    stacks.some(held => hasScope(held, scope)),
    `'${needle}' carries [${stacks.map(s => s.join(' ')).join(' | ')}], missing ${scope}`,
  ).toBe(true);
}

/** Whether the stack carries `scope` or one of its sub-scopes. */
function hasScope(scopes: readonly string[], scope: string): boolean {
  return scopes.some(held => held === scope || held.startsWith(`${scope}.`));
}

/** The scopes of every token whose text equals `needle`. */
function scopesOf(haystack: readonly Token[], needle: string): string[][] {
  const hits = haystack.filter(token => token.text === needle);
  if (hits.length === 0) {
    throw new Error(`no token '${needle}'`);
  }
  return hits.map(token => token.scopes);
}

/** Tokenizes multi-line source, threading the rule stack across lines. */
function tokenize(source: string): Token[] {
  const out: Token[] = [];
  let stack: null | StateStack = null;
  for (const line of source.split('\n')) {
    const result = grammar.tokenizeLine(line, stack);
    stack = result.ruleStack;
    for (const token of result.tokens) {
      out.push({
        scopes: token.scopes,
        text: line.slice(token.startIndex, token.endIndex),
      });
    }
  }
  return out;
}

describe('the dreamscript fallback grammar', () => {
  it('colors declarations, keywords, and builtin type spellings', () => {
    expectScope(tokens, 'main', 'entity.name.function');
    expectScope(tokens, 'const', 'keyword.other');
    expectScope(tokens, 'list', 'entity.name.type');
    expectScope(tokens, 'int', 'storage.type.builtin');
    expectScope(tokens, '-', 'keyword.operator');
    expectScope(tokens, '>', 'keyword.operator');
  });

  it('colors member calls as functions and bare members as members', () => {
    expectScope(tokens, 'push', 'entity.name.function');
    expectScope(tokens, 'x', 'variable.other.member');
  });

  it('colors the comptime, deinit, and move surface forms and the ref and cell heads', () => {
    const surface = tokenize(
      [
        'struct pool: ~Copyable {',
        '  slot: cell[int],',
        '  deinit { }',
        '}',
        'fn fill(comptime n: int) -> () { }',
        'fn lend(r: ref[list[int]], move xs: list[int]) -> () { }',
        '',
      ].join('\n'),
    );
    expectScope(surface, 'comptime', 'keyword.other');
    expectScope(surface, 'deinit', 'keyword.other');
    expectScope(surface, 'move', 'keyword.other');
    expectScope(surface, 'cell', 'entity.name.type');
    expectScope(surface, 'ref', 'entity.name.type');
  });

  it('embeds full expression highlighting inside brace interpolation holes', () => {
    expectScope(tokens, 'n: ', 'string.quoted.double');
    expectScope(tokens, 'xs', 'variable.other.readwrite');
    expectScope(tokens, 'len', 'entity.name.function');
    expectScope(tokens, ' tail ', 'string.quoted.double');
  });

  it('colors simple $ident holes as variables', () => {
    expectScope(tokens, 'n', 'variable.other.readwrite');
  });

  it('never interpolates inside raw strings', () => {
    const raw = tokenize('const raw = r"C:\\\\${x}"\n');
    const body = raw.find(token => token.text.includes('C:\\'));
    expect(body, 'the raw body answered no token').toBeDefined();
    if (!body) {
      return;
    }
    expect(
      hasScope(body.scopes, 'string.quoted.raw'),
      'the raw body stays string',
    ).toBe(true);
    expect(
      raw.some(token => hasScope(token.scopes, 'meta.interpolation')),
      'no interpolation inside the raw string',
    ).toBe(false);
  });

  it('roots every token in the base scope', () => {
    for (const token of tokens) {
      expect(token.scopes[0]).toBe('source.ds');
    }
  });
});
