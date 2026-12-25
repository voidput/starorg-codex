// The Mining tab's signature lookup asks the same number again after an error. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const src = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');

test('asking the same number again is a new question', () => {
  assert.match(src('../src/lib/stores/miningScan.svelte.ts'), /ask\(n: number\) \{[^}]*this\.asks\+\+;/);
  assert.match(src('../src/components/commodities/MiningSignature.svelte'), /\$effect\(\(\) => \{[^}]*void miningScan\.asks;/);
});
