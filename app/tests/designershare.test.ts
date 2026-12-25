// Sharing (lib/designer/share.ts): files and codes out, and the import preview in: caps before
// parsing, the button list with real actions, identity and newer items, removed dangerous
// buttons, contrast failures, fresh ids and names that never overwrite.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { CODE_MAX_CHARS, FILE_MAX_BYTES, INFLATED_MAX_BYTES, SHARE_FORMAT, applyImport, buildPreview, crc32, decodeShareCode, encodeShareCode, exportDesign, exportLook, exportPanel, fileNameFor, fromBase64Url, minify, readShareText, readShared, toBase64Url } from '../src/lib/designer/share.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { BUILTIN_LOOKS, type Look } from '../src/lib/designer/look.ts';
import { addPanel, newDesign } from '../src/lib/designer/designs.ts';
import type { Panel } from '../src/lib/designer/panel.ts';

const mine: Panel = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Lights box',
  size: { default: [8, 6], min: [4, 3], max: [24, 12] },
  elements: [
    { kind: 'button', at: [0, 0, 12, 12], action: 'v_lights', label: 'Lights', state: 'control.lights' },
    { kind: 'button', at: [12, 0, 12, 12], action: 'v_self_destruct', label: 'Lights' },
    { kind: 'readout', at: [0, 12, 12, 12], signal: 'identity.handle' },
    { kind: 'hologram', at: [12, 12, 12, 12] } as never,
  ],
};
const ugly: Look = { ...structuredClone(BUILTIN_LOOKS.dark), name: 'Low contrast', colour: { ...BUILTIN_LOOKS.dark.colour, muted: '#20242a' } };

const take = (text: string, opts = {}) => {
  const r = readShareText(text);
  assert.ok(r.ok, JSON.stringify(r));
  const p = buildPreview(r.doc, opts);
  assert.ok(p.ok, JSON.stringify(p));
  return p.preview;
};

test('a panel file: envelope, allowlisted, a file name from its name', () => {
  const f = exportPanel({ ...mine, evil: 1 } as Panel, '2.0.0');
  assert.equal(f.fileName, 'lights-box.codexlayout.json');
  const doc = JSON.parse(f.text);
  assert.equal(doc.format, SHARE_FORMAT);
  assert.equal(doc.kind, 'panel');
  assert.ok(!('evil' in doc.panels[0]));
  assert.ok(!/author|date|input/.test(Object.keys(doc).join(',')));
  assert.equal(fileNameFor('  '), 'shared.codexlayout.json');
});

test('the preview lists each button with its real action, marks relabels, removes dangerous ones unless kept', () => {
  const text = exportPanel(mine, '2.0.0').text;
  const p = take(text);
  const pv = p.panels[0]!;
  assert.deepEqual(pv.removed.map((b) => [b.label, b.action]), [['Lights', 'v_self_destruct']]);
  assert.deepEqual(pv.buttons.map((b) => [b.label, b.action, b.relabelled]), [['Lights', 'v_lights', false]]);
  assert.deepEqual(pv.identity.map((x) => x.signal), ['identity.handle']);
  assert.deepEqual(pv.newer.map((x) => [x.what, x.name]), [['kind', 'hologram']]);
  const kept = take(text, { keepDangerous: true }).panels[0]!;
  assert.equal(kept.removed.length, 0);
  assert.ok(kept.buttons.some((b) => b.action === 'v_self_destruct' && b.relabelled && b.dangerous));
  const listed = take(text, { gameActions: new Set(['v_toggle_qdrive_engagement']) }).panels[0]!;
  assert.deepEqual(listed.unlisted, ['v_lights']);
});

test('a look file: contrast failures are in the preview', () => {
  const p = take(exportLook(ugly, '2.0.0').text);
  assert.equal(p.kind, 'look');
  assert.ok(p.looks[0]!.failures.some((f) => f.kind === 'contrast' && f.fg === 'muted'));
  // A bare look document reads too.
  assert.equal(take(JSON.stringify(BUILTIN_LOOKS.ops)).looks[0]!.name, 'Operations');
});

test('a design file carries its user panels and look by index; applying gives fresh ids and never overwrites', () => {
  let d = newDesign('mine-1', 'Deck', 'wide', 'look-own', 'touch');
  d = addPanel(d, 0, 'wide', 'panel-own', [8, 6], {}, 'p1')!;
  d = addPanel(d, 0, 'wide', 'builtin-speed', [8, 6], {}, 'p2')!;
  const f = exportDesign(d, '2.0.0', (id) => (id === 'panel-own' ? { ...mine, elements: [mine.elements[0]!] } : null), (id) => (id === 'look-own' ? BUILTIN_LOOKS.conduit : null));
  const doc = JSON.parse(f.text);
  assert.equal(doc.kind, 'mfd');
  assert.equal(doc.layouts[0].hints.look, 'l0');
  assert.deepEqual(doc.layouts[0].pages[0].panels, [{ id: 'p1', panel: 'u0' }, { id: 'p2', panel: 'builtin-speed' }]);
  assert.ok(!f.text.includes('mine-1') && !f.text.includes('panel-own'), 'own ids replaced by indexes');
  const p = take(f.text);
  assert.equal(p.madeFor, 'touch');
  assert.deepEqual(p.design!.pages[0]!.panels, ['Lights box', 'Speed']);
  const res = applyImport(p, { panelIds: ['x'], lookIds: [], designIds: ['mine-1'], panelNames: ['Lights box'], lookNames: [], designNames: ['Deck'] });
  assert.equal(res.panels.length, 1);
  assert.equal(res.panels[0]!.panel.name, 'Lights box (imported)');
  assert.match(res.panels[0]!.id, /^panel-/);
  assert.equal(res.design!.name, 'Deck (imported)');
  assert.notEqual(res.design!.id, 'mine-1');
  assert.equal(res.design!.pages[0]!.panels[0]!.panel, res.panels[0]!.id);
  assert.equal(res.design!.pages[0]!.panels[1]!.panel, 'builtin-speed');
  assert.equal(res.design!.hints.look, res.looks[0]!.id);
});

test('a design naming a panel this build lacks says so', () => {
  const d = addPanel(newDesign('a', 'A', 'wide', 'hud'), 0, 'wide', 'builtin-radar-9000', [4, 4], {}, 'p1')!;
  const p = take(exportDesign(d, '2', () => null, () => null).text);
  assert.deepEqual(p.design!.missing, ['builtin-radar-9000']);
});

test('caps come before parsing; newer versions and other kinds are refused', () => {
  const big = `{"format":"${SHARE_FORMAT}","pad":"${'x'.repeat(FILE_MAX_BYTES)}"}`;
  const r = readShareText(big);
  assert.equal(r.ok, false);
  // Multi-byte text counts its bytes.
  assert.equal(readShareText(`"${'é'.repeat(FILE_MAX_BYTES / 2 + 10)}"`).ok, false);
  const newer = readShareText(JSON.stringify({ format: SHARE_FORMAT, version: 2, kind: 'panel' }));
  assert.ok(newer.ok);
  const b = buildPreview(newer.doc);
  assert.equal(b.ok, false);
  assert.match(!b.ok ? b.error : '', /newer version/);
  const other = buildPreview(JSON.parse(JSON.stringify({ format: SHARE_FORMAT, version: 1, kind: 'profile' })));
  assert.match(!other.ok ? other.error : '', /profile file/);
  assert.equal(readShareText('not json').ok, false);
});

test('a hostile panel: 5 000 elements (as many as fit a file), a rule 50 deep, an icon outside the list', () => {
  let deep: unknown = { signal: 'ship.speed', above: 1 };
  for (let i = 0; i < 50; i++) deep = { all: [deep] };
  const raw = { format: 'starorg-codex-panel', version: 1, name: 'H', size: { default: [4, 4] }, elements: [{ kind: 'readout', at: [0, 0, 4, 4], signal: 'ship.speed', show: deep }, { kind: 'readout', at: [4, 0, 4, 4], signal: 'ship.speed', icon: 'skull' }, ...Array.from({ length: 5_000 }, (_, i) => ({ kind: 'frame', at: [i % 24, 4 + (Math.floor(i / 24) % 20), 1, 1] }))] };
  const p = take(JSON.stringify(raw)).panels[0]!;
  assert.ok(p.panel.elements.length <= 48);
  assert.ok(p.issues.some((i) => i.code === 'bad_rule'));
  assert.ok(p.issues.some((i) => i.code === 'bad_icon'));
});

test('codes: SCL1 round trip with checksum; SCL0 without compression; damage and size refused', async () => {
  const json = minify(exportPanel(BUILTIN_PANELS['builtin-speed']!, '2.0.0'));
  const code = await encodeShareCode(json);
  assert.match(code, /^SCL1\.[A-Za-z0-9_-]+\.[0-9a-f]{8}$/);
  const back = await decodeShareCode(code);
  assert.deepEqual(back, { ok: true, text: json });
  const r = await readShared(code);
  assert.ok(r.ok);
  const bytes = new TextEncoder().encode(json);
  const zero = `SCL0.${toBase64Url(bytes)}.${crc32(bytes).toString(16).padStart(8, '0')}`;
  assert.deepEqual(await decodeShareCode(zero), { ok: true, text: json });
  const bad = code.slice(0, -1) + (code.endsWith('0') ? '1' : '0');
  assert.equal((await decodeShareCode(bad)).ok, false);
  assert.equal((await decodeShareCode(`SCL1.${'A'.repeat(CODE_MAX_CHARS)}.00000000`)).ok, false);
  assert.match(((await decodeShareCode('SCL2.abc.00000000')) as { error: string }).error, /newer/);
  // A deflate bomb: 2 MB of spaces compresses small; the reader stops past 512 KB.
  const bomb = await encodeShareCode(' '.repeat(INFLATED_MAX_BYTES * 4));
  assert.ok(bomb.length < CODE_MAX_CHARS);
  const d = await decodeShareCode(bomb);
  assert.equal(d.ok, false);
  assert.equal(crc32(new TextEncoder().encode('123456789')), 0xcbf43926);
  assert.deepEqual(fromBase64Url(toBase64Url(new Uint8Array([251, 255, 0]))), new Uint8Array([251, 255, 0]));
});

test('a design file carries its page logic with page ids as indexes', () => {
  let d = newDesign('mine-9', 'Logic', 'wide', 'hud');
  d = { ...d, pages: [{ ...d.pages[0]!, id: 'my-page-x' }], logic: { on: true, rules: [{ when: { signal: 'game.on_foot', is: true }, page: 'my-page-x' }], default: 'my-page-x', wait_ms: 500 } };
  const doc = JSON.parse(exportDesign(d, '2', () => null, () => null).text);
  assert.deepEqual(doc.layouts[0].logic, { on: true, rules: [{ when: { signal: 'game.on_foot', is: true }, page: 'page-1' }], default: 'page-1', wait_ms: 500 });
  const p = buildPreview(doc);
  assert.ok(p.ok && p.preview.design!.design.logic!.rules.length === 1);
});

test('every code made decodes; one that would pass the import cap is not made', async () => {
  let seed = 7;
  const rnd = () => ((seed = (seed * 1103515245 + 12345) % 2 ** 31) / 2 ** 31);
  for (const n of [0, 10, 1000, 20_000]) {
    const json = JSON.stringify({ t: Array.from({ length: n }, () => Math.floor(rnd() * 36).toString(36)).join('') });
    const code = await encodeShareCode(json);
    assert.ok(code, `${n}`);
    assert.ok(code.length <= CODE_MAX_CHARS);
    assert.deepEqual(await decodeShareCode(code), { ok: true, text: json });
  }
  const { randomBytes } = await import('node:crypto');
  const noisy = JSON.stringify({ t: randomBytes(60_000).toString('base64') });
  assert.equal(await encodeShareCode(noisy), null, 'too long for a code');
});

test('a file carries only its own kind of item', () => {
  const look = take(JSON.stringify({ format: SHARE_FORMAT, version: 1, kind: 'look', name: 'L', looks: [BUILTIN_LOOKS.ops], panels: [mine] }));
  assert.equal(look.panels.length, 0);
  const panel = take(JSON.stringify({ format: SHARE_FORMAT, version: 1, kind: 'panel', name: 'P', panels: [mine], looks: [BUILTIN_LOOKS.ops] }));
  assert.equal(panel.looks.length, 0);
});

test('a shared design keeps "Follow the ship\'s maker"', () => {
  const d = newDesign('a', 'A', 'wide', 'maker-drake');
  d.hints.follow_maker = true;
  const r = applyImport(take(exportDesign(d, '2', () => null, () => null).text), { panelIds: [], lookIds: [], designIds: [], panelNames: [], lookNames: [], designNames: [] });
  assert.deepEqual(r.design!.hints, { shape: 'wide', look: 'maker-drake', follow_maker: true });
});
