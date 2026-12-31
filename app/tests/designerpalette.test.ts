// Several accents in one look (`palette`: lib/designer/look.ts, palette.ts; docs/plans/specs/
// v2-panel-designer.md 5.2): what is read, what is refused, which accent goes where, and that a look
// without one draws exactly as before.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { BUILTIN_LOOKS, BUILTIN_LOOK_IDS, MAX_ACCENTS, THEME_IDS, checkLook, contrastRatio, lookToCssVars, mixColours, parseLook, type Look, type LookPalette } from '../src/lib/designer/look.ts';
import { elementTurn, elementVars, keyGroup, rowVars, turnLook } from '../src/lib/designer/palette.ts';
import { buildPreview, exportLook, packDocText, readShareText } from '../src/lib/designer/share.ts';

const ops = BUILTIN_LOOKS.ops!;
const palette: LookPalette = { accents: ['#5ec8f0', '#e88ad0', '#e8d9b0'], spread: 'parts', rows: 'on', keys: 'plain' };
const many: Look = { ...ops, name: 'Many', palette };
const read = (v: unknown) => {
  const r = parseLook(v);
  assert.ok(r.ok);
  return r as { look: Look; issues: { path: string; code: string }[] };
};
const el = (o: object) => ({ kind: 'readout', at: [0, 0, 6, 6], signal: 'ship.speed', ...o }) as never;

test('looks from before palettes: not one value or CSS variable has changed', () => {
  const old = BUILTIN_LOOK_IDS.filter((id) => !THEME_IDS.includes(id));
  const sum = createHash('sha256').update(JSON.stringify(old.map((id) => [id, BUILTIN_LOOKS[id], lookToCssVars(BUILTIN_LOOKS[id]!)]))).digest('hex').slice(0, 16);
  assert.equal(old.length, 24);
  // 2026-12-27: every look gained the derived --look-well (look.ts depthOf), the panels' --cp-well; no token changed.
  // 2026-12-29: seven makers took the colour measured from their cockpits (makers.ts); Argo and Greycat a lemon caution.
  // 2026-12-30: each look names the form of its scales (variants.instrument) and has the inks of its lit lamps (--look-on-warn, --look-on-danger); no colour changed.
  assert.equal(sum, 'a6e8d1d6c24f7ccb', 'taken before palettes existed: these looks are in saved designs, change them only on purpose');
  for (const id of old) {
    const l = BUILTIN_LOOKS[id]!;
    assert.equal(turnLook(l, 3), l);
    assert.equal(elementTurn(l, 1, el({})), null);
    assert.equal(elementVars(l, 1), '');
    assert.deepEqual(rowVars(l, 1), {});
  }
});

test('a palette is read by allowlist: two to five plain colours, known words', () => {
  assert.deepEqual(read(many).look, many);
  assert.deepEqual(read(many).issues, []);
  const odd = read({ ...many, palette: { accents: [...palette.accents, '#111111', '#222222', '#333333', '#444444'], spread: 'random', rows: 1, keys: 'tint', script: 'x' } });
  assert.ok(odd.look.palette!.accents.length <= MAX_ACCENTS);
  assert.deepEqual({ ...odd.look.palette!, accents: [] }, { accents: [], spread: 'panels', rows: 'off', keys: 'tint' });
  assert.ok(odd.issues.length >= 2);
  for (const accents of [['#5ec8f0'], ['url(x)', 'red', '#5ec8f0'], 'x', undefined]) assert.equal(read({ ...many, palette: { ...palette, accents } }).look.palette, undefined, 'one accent is no palette');
  assert.equal(read({ ...many, palette: 7 }).look.palette, undefined);
});

test('checks cover every accent: on the surface, with its ink, apart from the states and from each other', () => {
  assert.deepEqual(checkLook(many), []);
  const bad = (accents: string[]) => checkLook({ ...many, palette: { ...palette, accents } }).filter((f) => f.kind === 'palette');
  assert.ok(bad([palette.accents[0]!, '#101820']).some((f) => f.kind === 'palette' && f.n === 2 && f.by === 'contrast'));
  for (const tone of ['ok', 'warn', 'danger'] as const) assert.ok(bad([palette.accents[0]!, ops.colour[tone].slice(0, 7)]).some((f) => f.kind === 'palette' && f.on === tone && f.by === 'distance'), tone);
  assert.ok(bad([palette.accents[0]!, palette.accents[0]!]).some((f) => f.kind === 'palette' && f.on === 'accent'));
});

test('accents go by place, the same each time; the states never change', () => {
  assert.deepEqual([0, 1, 2, 3].map((t) => turnLook(many, t).colour.accent), [...palette.accents, palette.accents[0]]);
  assert.equal(turnLook(many, 1), turnLook(many, 1), 'worked out once');
  for (const t of [0, 1, 2]) {
    const c = turnLook(many, t).colour;
    for (const k of ['ok', 'warn', 'danger', 'text', 'muted', 'surface', 'bg'] as const) assert.equal(c[k], ops.colour[k]);
    assert.ok(contrastRatio(c.on_accent, c.accent) >= 4.5);
    assert.ok(contrastRatio(c.heading, c.surface, c.bg.slice(0, 7)) >= 4.5);
  }
  assert.deepEqual([el({}), el({ at: [6, 0, 6, 6] })].map((e) => elementTurn(many, 0, e)), [1, 2]);
  assert.equal(elementTurn({ ...many, palette: { ...palette, spread: 'panels' } }, 0, el({})), null, 'one accent to a panel');
  assert.equal(Object.keys(rowVars(many, 0)).length, 6);
});

test('a track stays apart from its fill in every accent, also where the look has a solid one', () => {
  const looks = [...THEME_IDS.filter((id) => BUILTIN_LOOKS[id]!.palette).map((id) => [id, BUILTIN_LOOKS[id]!] as const), ...['#304050', '#304050ff', '#304050e0'].map((track) => [track, { ...many, colour: { ...many.colour, track } }] as const)];
  for (const [id, l] of looks)
    l.palette!.accents.forEach((a, t) => {
      const c = turnLook(l, t).colour;
      assert.match(c.track, /^#[0-9a-f]{8}$/i);
      assert.ok(elementVars(l, t).includes(`--look-track: ${c.track}`), 'the same track on one element as on the panel');
      const ground = c.surface.slice(0, 7);
      const drawn = mixColours(a, ground, parseInt(c.track.slice(7), 16) / 255);
      assert.ok(contrastRatio(a, drawn) >= 2, `${id} ${a}: ${contrastRatio(a, drawn).toFixed(2)} on its track`);
    });
  assert.equal(turnLook(BUILTIN_LOOKS.pennant!, 1).colour.track, `${BUILTIN_LOOKS.pennant!.palette!.accents[1]}2e`, 'a see-through one keeps its strength');
});

test('keys: by what they work on, the same on every panel', () => {
  assert.deepEqual(['v_toggle_landing_system', 'v_weapon_cycle_missile_fwd', 'v_power_toggle', 'v_toggle_mining_mode', 'emote_wave'].map(keyGroup), [0, 1, 2, 3, 4]);
  // Whole words: no "light" in "flight", no "stance" in "distance".
  assert.deepEqual(['v_set_flight_mode', 'v_flight_advanced_hud_on', 'v_flightready', 'v_lights', 'v_light_amplification_on', 'toggle_flashlight', 'toggleEquipHelmet', 'v_enter_remote_turret_1', 'tractor_beam_vehicle_increase_distance'].map(keyGroup), [0, 0, 2, 3, 3, 4, 4, 0, 3]);
  const key = el({ kind: 'button', action: 'v_power_toggle' });
  assert.equal(elementTurn(many, 0, key), elementTurn(many, 2, key));
});

test('a shared look and one in a pack keep the palette', () => {
  const got = readShareText(exportLook(many, '2.0.0').text);
  assert.ok(got.ok);
  const p = buildPreview(got.doc);
  assert.ok(p.ok);
  assert.deepEqual(p.preview.looks[0]!.look.palette, palette);
  assert.deepEqual(read(JSON.parse(packDocText('look', many))).look, many);
});
