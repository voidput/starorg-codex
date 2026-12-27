/**
 * What the MCP server knows about cockpit designs is generated from the designer
 * (scripts/gen-design-guide.ts); these fail when a file is out of date, and check that a design an
 * assistant reads and hands back unchanged is the same design to the app's import.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { isDeepStrictEqual } from 'node:util';
import { EXAMPLE, FILES, checkTables, exportFixture, guide, readyMade } from '../scripts/gen-design-guide.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { parseDesign } from '../src/lib/designer/designs.ts';
import { BUILTIN_LOOKS } from '../src/lib/designer/look.ts';
import { DANGEROUS_ACTIONS } from '../src/lib/designer/panel.ts';
import { FILE_MAX_BYTES, buildPreview, exportDesign, exportLook, exportOverlay, exportPanel, type ImportPreview } from '../src/lib/designer/share.ts';
import { SIGNALS } from '../src/lib/designer/signals.ts';

test('the generated files are up to date', () => {
  for (const f of FILES) {
    const have = readFileSync(new URL(`../scripts/${f.path}`, import.meta.url), 'utf8');
    assert.ok(have === f.text(), `${f.path} is out of date: run \`node scripts/gen-design-guide.ts\` in app/ and commit it`);
  }
});

test('the field tables are what the parsers read', () => {
  checkTables();
});

function imported(doc: unknown): ImportPreview {
  const r = buildPreview(doc as Record<string, unknown>);
  assert.ok(r.ok, r.ok ? '' : r.error);
  assert.deepEqual(r.preview.unreadable, []);
  for (const p of r.preview.panels) assert.deepEqual([p.issues, p.newer, p.identity], [[], [], []], p.name);
  for (const l of r.preview.looks) assert.deepEqual([l.issues, l.failures], [[], []], l.name);
  assert.deepEqual(r.preview.design?.missing ?? [], []);
  return r.preview;
}

/** The preview shared again: the same file when the import changed nothing. */
function again(p: ImportPreview): unknown {
  const f =
    p.kind === 'mfd'
      ? exportDesign(
          p.design!.design,
          '',
          (id) => p.panels.find((x) => `u${x.index}` === id)?.panel ?? null,
          (id) => p.looks.find((x) => `l${x.index}` === id)?.look ?? null,
        )
      : p.kind === 'panel'
        ? exportPanel(p.panels[0]!.panel, '')
        : p.kind === 'overlay'
          ? exportOverlay(p.overlay!.design, '', (id) => p.panels.find((x) => `u${x.index}` === id)?.panel ?? null, (id) => p.looks.find((x) => `l${x.index}` === id)?.look ?? null)
          : exportLook(p.looks[0]!.look, '');
  const { app: _, ...doc } = JSON.parse(f.text);
  return doc;
}

test('every ready-made item handed back as it was read imports unchanged', () => {
  const all = readyMade() as Record<string, Record<string, { document: Record<string, unknown> }>>;
  assert.equal(Object.keys(all.panel!).length, Object.keys(BUILTIN_PANELS).length);
  assert.equal(Object.keys(all.look!).length, Object.keys(BUILTIN_LOOKS).length);
  for (const items of Object.values(all)) {
    for (const [id, { document }] of Object.entries(items)) {
      const text = JSON.stringify(document);
      assert.ok(text.length < FILE_MAX_BYTES, id);
      const p = buildPreview(JSON.parse(text), { keepDangerous: true });
      assert.ok(p.ok, id);
      assert.deepEqual(again(p.preview), JSON.parse(text), id);
    }
  }
});

test('the example and the shared design of a player import cleanly', () => {
  imported(EXAMPLE);
  const { exports: e } = exportFixture() as { exports: Record<string, { document: Record<string, unknown> }> };
  for (const k of ['panel', 'look']) assert.deepEqual(again(imported(e[k]!.document)), e[k]!.document);
  const r = buildPreview(e.design!.document);
  assert.ok(r.ok);
  assert.deepEqual(r.preview.design!.missing, ['panel-gone']);
  assert.deepEqual(again(r.preview), e.design!.document);
  const o = buildPreview(e.overlay!.document);
  assert.ok(o.ok);
  assert.deepEqual(o.preview.overlay!.missing, ['panel-gone']);
  assert.deepEqual(again(o.preview), e.overlay!.document);
  assert.ok(!JSON.stringify(e.overlay).includes('crime_stat'));
});

/** Whether the import says something about a design, or reads something else than it was given. */
function noticed(doc: Record<string, unknown>): boolean {
  const r = buildPreview(structuredClone(doc));
  assert.ok(r.ok);
  const [p] = r.preview.panels;
  const d = r.preview.design!;
  const { panels, layouts } = doc as { panels: unknown[]; layouts: unknown[] };
  const plain = (v: unknown) => JSON.parse(JSON.stringify(v));
  return !p || p.issues.length + p.newer.length + p.identity.length + d.missing.length + parseDesign(layouts[0])!.issues.length > 0 || !isDeepStrictEqual(plain(p.panel), panels[0]) || !isDeepStrictEqual(plain(d.design), layouts[0]);
}

test('every shared bad example is noticed by the import (the first check in Rust reads the same list)', () => {
  const file = new URL('../../crates/starorg-mcp/tests/fixtures/bad-examples.json', import.meta.url);
  const { examples } = JSON.parse(readFileSync(file, 'utf8')) as { examples: { what: string; at: (string | number)[]; value: unknown }[] };
  assert.ok(examples.length > 20);
  assert.equal(noticed(EXAMPLE), false);
  for (const x of examples) {
    const doc = structuredClone(EXAMPLE) as unknown as Record<string, unknown>;
    let o = doc as Record<string | number, unknown>;
    for (const k of x.at.slice(0, -1)) o = o[k] as Record<string | number, unknown>;
    o[x.at.at(-1)!] = x.value;
    assert.ok(noticed(doc), x.what);
  }
});

test('the guide offers no identity signal, and names every dangerous action', () => {
  const g = guide() as { signals: Record<string, string>; identity: string[]; uses: Record<string, string[]>; dangerous: string[] };
  for (const s of SIGNALS) assert.equal(Object.hasOwn(g.signals, s.id), (!s.identity || s.family === 'nav') && s.retired === null, s.id);
  for (const id of g.identity) for (const [use, ids] of Object.entries(g.uses)) assert.ok(!ids.includes(id), `${use} ${id}`);
  assert.deepEqual(g.dangerous, [...DANGEROUS_ACTIONS]);
});
