/** Open in Lab: which channels offer it, and that every ship page is one the backend knows. */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { LAB_SHIP_PAGES, labHas, labItemHint } from '../src/lib/lab.ts';

test('only LIVE and PTU have Lab pages', () => {
  for (const c of ['LIVE', 'PTU', 'live']) assert.ok(labHas(c), c);
  for (const c of ['EPTU', 'TECH-PREVIEW', 'HOTFIX', '', null, undefined]) assert.ok(!labHas(c), String(c));
});

test('an item says which Lab page it opens', () => {
  assert.match(labItemHint({ kind: 'missile', record: 'misl_x' }), /Missiles and countermeasures/);
  assert.match(labItemHint({ kind: 'armor', slot: 'core', record: 'x' }), /Personal kit/);
});

test('the ship pages are the variants of LabShipPage', () => {
  const rs = readFileSync(new URL('../src-tauri/src/contract/types.rs', import.meta.url), 'utf8');
  const body = /pub enum LabShipPage \{([^}]*)\}/.exec(rs)![1]!;
  const ids = [...body.matchAll(/([A-Z]\w+),/g)].map((m) => m[1]!.replace(/(?!^)([A-Z])/g, '-$1').toLowerCase());
  assert.deepEqual(LAB_SHIP_PAGES.map((p) => p.id), ids);
});
