// The team parts (lib/designer/team.ts, components/designer/team.css; docs/plans/specs/
// relay-party-fleet.md 12): what a row says in every state, colours at their limits, a real 0 %
// against "not shared", times, the order kept, names as text only, and the contrast on the plates.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { RelayTeam, RelayTeamMember } from '../src/lib/contract/relay.ts';
import { PALETTE_GROUPS, newElement } from '../src/lib/designer/editor.ts';
import { BUILTIN_LOOKS, BUILTIN_LOOK_IDS, LARGE_PX, contrastRatio, lookToCssVars } from '../src/lib/designer/look.ts';
import { TEAM_KINDS, isBare, parsePanel, signalsOf, toStored } from '../src/lib/designer/panel.ts';
import { surfaceReport } from '../src/lib/designer/surfaces.ts';
import { NO_TEAM, SAMPLE_TEAM, countText, emptyText, fleetRows, helpKey, helpRows, linkView, listedRows, partyRows, percent, sinceText, targetView, teamFit, teamRow, toneOf } from '../src/lib/designer/team.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8')) as { relay_team: RelayTeam; relay_team_off: RelayTeam };
const real = samples.relay_team;
const of = (x: Partial<RelayTeamMember>): RelayTeamMember => ({ ...real.members.find((m) => m.name === 'Juno')!, host: false, ...x });
const src = (p: string) => readFileSync(new URL(`../src/components/designer/${p}`, import.meta.url), 'utf8');
const TEAM_FILES = ['TeamLamp', 'TeamBar', 'TeamMember', 'TeamHead', 'PartyElement', 'TargetElement', 'HelpElement'].map((f) => src(`elements/${f}.svelte`)).join('\n');

test('every state of a row in words', () => {
  const rows = Object.fromEntries(partyRows(real).map((r) => [r.name, r]));
  assert.deepEqual([rows.Mara!.life!.word, rows.Mara!.life!.time, rows.Mara!.help, rows.Mara!.lamp], ['INCAPACITATED', '0:42', true, 'down']);
  assert.deepEqual([rows.Ibis!.life!.word, rows.Ibis!.life!.fresh], ['DOWN', true]);
  assert.deepEqual([rows.Orin!.life!.word, rows.Orin!.life!.time, rows.Orin!.lamp, rows.Orin!.life!.fresh], ['DEAD', '1:15', 'dead', false]);
  assert.deepEqual([rows['Test Pilot']!.me, rows['Test Pilot']!.sub, rows['Test Pilot']!.values.map((v) => `${v.label} ${v.text}`)], [true, 'RSI Perseus', ['HULL 87%', 'SHLD 100%']]);
  assert.deepEqual([rows.Juno!.host, rows.Juno!.values.map((v) => [v.text, v.tone])], [true, [['22%', 'danger'], ['0%', null]]]);
  assert.deepEqual([rows.Pax!.sub, rows.Pax!.values.map((v) => `${v.label} ${v.text}`)], ['On foot', ['HEALTH 64%']]);
  assert.deepEqual([rows.Quill!.sub, rows.Quill!.lamp, rows.Quill!.values.every((v) => v.level === null && v.text === 'not shared')], ['Ship not shared', 'dashed', true]);
  assert.deepEqual([rows.Sable!.note, rows.Tamsin!.note, rows.Vesper!.note], ['STALE 0:42', 'Waiting for data', 'DISCONNECTED']);
  // No row but the life rows says somebody is down, and no state is left without words.
  for (const r of Object.values(rows)) assert.ok(r.say.startsWith(r.name) && r.say.length > r.name.length + 3, r.say);
});

test('a health of 0 without a life state is a number, never a death', () => {
  const r = teamRow(of({ row: 'foot', health: 0, life: null }), 0);
  assert.equal(r.life, null);
  assert.deepEqual([r.values[0]!.text, r.values[0]!.tone], ['0%', 'danger']);
  assert.doesNotMatch(JSON.stringify(r), /dead|down/i);
});

test('a real 0 reads 0%, not shared is words, a gap in shared data is "no data"', () => {
  assert.deepEqual(teamRow(of({ hull: 0, shield: 0 }), 0).values.map((v) => [v.level, v.text]), [[0, '0%'], [0, '0%']]);
  assert.deepEqual(teamRow(of({ hull: null, shield: null }), 0).values.map((v) => [v.level, v.text]), [[null, 'no data'], [null, 'no data']]);
  const no = { ship: false, pilot: false, flight: false, location: false };
  assert.deepEqual(teamRow(of({ row: 'not_shared', shared: no, hull: null }), 0).values.map((v) => [v.level, v.text]), [[null, 'not shared'], [null, 'not shared']]);
  // Even a number that came along is not shown when its group is not shared.
  assert.equal(teamRow(of({ row: 'foot', shared: no, health: 0.5 }), 0).values[0]!.text, 'not shared');
  assert.equal(teamRow(of({ hull: Number.NaN }), 0).values[0]!.text, 'no data');
});

test('percent: what is left is never 0, what is missing never 100', () => {
  assert.deepEqual([0, 0.001, 0.224, 0.999, 1, 1.4, -1].map(percent), ['0%', '1%', '22%', '99%', '100%', '100%', '0%']);
});

test('colours at their limits: hull 50 and 25, health 50 and 30, a shield never', () => {
  assert.deepEqual([0.51, 0.5, 0.26, 0.25, 0].map((v) => toneOf('hull', v)), ['ok', 'warn', 'warn', 'danger', 'danger']);
  assert.deepEqual([0.51, 0.5, 0.31, 0.3, 0].map((v) => toneOf('health', v)), ['ok', 'warn', 'warn', 'danger', 'danger']);
  assert.deepEqual([1, 0.2, 0].map((v) => toneOf('shield', v)), [null, null, null]);
});

test('times: m:ss, then h:mm, and they run on between two answers', () => {
  assert.deepEqual([0, 9, 102, 3599, 3600, 7500].map(sinceText), ['0:00', '0:09', '1:42', '59:59', '1:00', '2:05']);
  const rows = partyRows(real, 30);
  assert.equal(rows.find((r) => r.name === 'Mara')!.life!.time, '1:12');
  assert.equal(rows.find((r) => r.name === 'Ibis')!.life!.fresh, false);
  assert.equal(rows.find((r) => r.name === 'Sable')!.note, 'STALE 1:12');
  assert.match(targetView(real.target ? real : null, 30)!.by, /^called by Juno 2:40$/);
});

test('the order is the client\'s; the fleet holds ships only, the strip the three worst known', () => {
  assert.deepEqual(partyRows(real).map((r) => r.name), real.members.map((m) => m.name));
  assert.deepEqual(fleetRows(real).map((r) => r.name), ['Juno', 'Test Pilot']);
  const five = [0.9, 0.1, 0.5, null, 0.3].map((hull, i) => of({ name: `P${i}`, hull }));
  const t = { ...real, members: five, fleet: [1, 4, 2, 0, 3, 3, 99, -1] };
  assert.deepEqual(fleetRows(t).map((r) => r.name), ['P1', 'P4', 'P2', 'P0', 'P3']);
  assert.deepEqual(fleetRows(t, 0, 'strip').map((r) => r.name), ['P1', 'P4', 'P2']);
});

test('broken answers draw nothing and throw nothing', () => {
  for (const t of [null, {}, { members: null, fleet: null }, { members: [null, 3], fleet: ['x'] }] as unknown as RelayTeam[]) {
    assert.deepEqual([partyRows(t), fleetRows(t), helpRows(t), targetView(t)], [[], [], [], null]);
    assert.equal(helpKey(t).state, 'off');
  }
});

test('calls for help run out, and the key says what it sends', () => {
  assert.deepEqual(helpRows(real).map((r) => [r.name, r.place, r.left]), [['Mara', 'Daymar', '1:40']]);
  assert.deepEqual(helpRows(real, 100), []);
  assert.deepEqual([helpKey(real).state, helpKey(real).sub], ['ready', 'Hold: sends your place, Area18']);
  assert.deepEqual([helpKey({ ...real, help: { ...real.help, left_s: 90 } }, 5).state, helpKey({ ...real, help: { ...real.help, left_s: 90 } }, 5).sub], ['calling', '1:25 left']);
  assert.equal(helpKey(samples.relay_team_off).sub, 'Start sharing to call for help');
});

test('nothing to show says why', () => {
  const at = (link: RelayTeam['link']) => ({ state: 'ok' as const, team: { ...samples.relay_team_off, link }, at: 0 });
  assert.equal(emptyText('party', NO_TEAM, 0), 'Not connected to your team');
  assert.equal(emptyText('party', at('live'), 0), 'No teammates yet');
  assert.equal(emptyText('target', at('live'), 0), 'No target called');
  assert.match(emptyText('fleet', at('unsupported'), 0)!, /does not send/);
  assert.equal(emptyText('party', at('live'), 2), null);
  // Even if something came along.
  assert.equal(emptyText('party', { ...at('live'), state: 'device' }, 2), 'Not shown on this device');
  assert.equal(emptyText('party', { ...at('live'), state: 'absent' }, 2), 'Not in this version');
  assert.deepEqual([linkView(at('live'))!.word, linkView(at('lost'))!.word, linkView(NO_TEAM)!.word, linkView({ ...NO_TEAM, state: 'device' })], ['LIVE', 'LINK LOST', 'OFF', null]);
});

test('counts and what fits', () => {
  assert.equal(countText(real, 10), '9');
  assert.equal(countText({ ...real, count: 15 }, 12), '12 of 15');
  assert.deepEqual(teamFit({ h: 100, rowH: 20, n: 5 }), { shown: 5, more: 0 });
  assert.deepEqual(teamFit({ h: 100, rowH: 20, n: 8, lineH: 10 }), { shown: 4, more: 4 });
  assert.deepEqual(teamFit({ h: 40, rowH: 20, n: 9, cols: 4 }), { shown: 7, more: 2 });
  assert.deepEqual(teamFit({ h: 500, rowH: 20, n: 9, max: 3 }), { shown: 3, more: 6 });
});

test('the designer\'s made-up team has every state the parts draw', () => {
  const rows = partyRows(SAMPLE_TEAM);
  for (const s of ['downed', 'down', 'dead']) assert.ok(rows.some((r) => r.life?.state === s), s);
  for (const l of ['live', 'stale', 'dashed', 'left']) assert.ok(rows.some((r) => r.lamp === l), l);
  assert.ok(rows.some((r) => r.me) && rows.some((r) => r.host) && rows.some((r) => r.sub === 'On foot' && !r.life));
});

test('the four kinds: fields kept, wrong ones dropped, no signal bound', () => {
  assert.deepEqual(PALETTE_GROUPS.find((g) => g.label === 'Team')!.kinds, TEAM_KINDS);
  const doc = (elements: object[]) => ({ format: 'starorg-codex-panel', version: 1, name: 'T', size: { default: [8, 6], min: [4, 3], max: [24, 12] }, elements });
  const good = [
    { kind: 'party', at: [0, 0, 12, 24], size: 'strip', max: 5, hide_empty: true, hide_me: true, label: 'Wing' },
    { kind: 'fleet', at: [12, 0, 12, 12], size: 'compact' },
    { kind: 'target', at: [12, 12, 12, 6], hide_empty: false },
    { kind: 'help', at: [12, 18, 12, 6], max: 2 },
  ];
  const p = parsePanel(doc(good));
  assert.ok(p.ok);
  assert.deepEqual(p.panel.elements, good);
  assert.deepEqual((toStored(p.panel) as { elements: unknown }).elements, good);
  assert.deepEqual(signalsOf(p.panel), []);
  assert.ok(isBare(p.panel) && !isBare({ ...p.panel, title: 'Team' }));
  // "Leave me out" is a party's only; a fleet drops it.
  const fleetMe = parsePanel(doc([{ kind: 'fleet', at: [0, 0, 24, 24], hide_me: true }]));
  assert.ok(fleetMe.ok && !('hide_me' in fleetMe.panel.elements[0]!));
  const bad = parsePanel(doc([{ kind: 'party', at: [0, 0, 24, 24], size: 'xl', max: 99, hide_empty: 'yes', hide_me: 'yes', members: [1] }]));
  assert.ok(bad.ok);
  assert.deepEqual(Object.keys(bad.panel.elements[0]!).filter((k) => k !== 'max').sort(), ['at', 'kind']);
  assert.ok((bad.panel.elements[0] as { max?: number }).max === undefined || (bad.panel.elements[0] as { max?: number }).max! <= 12);
  for (const k of TEAM_KINDS) assert.deepEqual(newElement(k, [0, 0, 24, 24]), { kind: k, at: [0, 0, 24, 24] });
  const where = Object.fromEntries(surfaceReport(p.panel).map((r) => [r.surface, r.reasons.join(' ')]));
  assert.match(where.device!, /not shown on a device/);
  assert.match(where.overlay!, /only with this source's Teammates switch on/);
  assert.equal(where.main, '');
  assert.equal(where.display, '');
});

test('"Leave me out of the list": your row goes, the head still counts you, "+N more" counts what is listed', () => {
  const all = partyRows(real);
  const me = all.filter((r) => r.me);
  assert.equal(me.length, 1);
  assert.deepEqual(listedRows({ kind: 'party' }, all), all, 'off by default: as before');
  const listed = listedRows({ kind: 'party', hide_me: true }, all);
  assert.deepEqual(listed.map((r) => r.key), all.filter((r) => !r.me).map((r) => r.key));
  assert.deepEqual(listedRows({ kind: 'fleet', hide_me: true }, all), all, 'a fleet lists every ship');
  // The head: people in the room, you too (the relay's count; the rows the client has without it).
  assert.equal(countText(real, all.length), String(real.count));
  assert.equal(countText({ ...real, count: undefined } as unknown as RelayTeam, all.length), String(all.length));
  assert.notEqual(countText({ ...real, count: undefined } as unknown as RelayTeam, listed.length), String(all.length), 'the listed rows alone would leave you out');
  // What does not fit is counted from the rows listed.
  const fit = teamFit({ h: 100, rowH: 30, n: listed.length, lineH: 14, gap: 4 });
  assert.equal(fit.shown + fit.more, listed.length);
  // Alone in the room: the part's own empty line.
  const alone = { ...real, count: 1, members: real.members.filter((m) => m.me) };
  const rows = listedRows({ kind: 'party', hide_me: true }, partyRows(alone));
  assert.deepEqual([rows.length, emptyText('party', { state: 'ok', team: alone, at: 0 }, rows.length)], [0, 'No teammates yet']);
});

test('names are text, never markup; the parts reach nothing by themselves', () => {
  assert.doesNotMatch(TEAM_FILES, /\{@html|innerHTML|setInterval|localStorage|console\./);
  assert.doesNotMatch(TEAM_FILES, /contract\/client|relayApi|stores\//);
  // The only key is Need help's: an overlay lets clicks through.
  for (const f of ['PartyElement', 'TargetElement', 'TeamMember']) assert.doesNotMatch(src(`elements/${f}.svelte`), /<button|onclick/, f);
  // The store reads for whoever holds it and empties when the last one lets go.
  const store = readFileSync(new URL('../src/lib/stores/team.svelte.ts', import.meta.url), 'utf8');
  assert.match(store, /#stop\(\): void \{[\s\S]*this\.feed = NO_TEAM;/);
  assert.match(src('CustomPanel.svelte'), /if \(!live \|\| !teamed\) return;\s*return team\.hold\(\);/);
});

test('every built-in look: the words of the parts read on their plate, over a white and a black picture', () => {
  // The plate is the look's surface laid three deep (team.css).
  const css = src('team.css');
  assert.match(css, /\.cp-tm-empty \{\s*background: linear-gradient\(var\(--look-surface\), var\(--look-surface\)\), linear-gradient\(var\(--look-surface\), var\(--look-surface\)\), var\(--look-surface\);/);
  const rgba = (v: string): [number, number, number, number] => {
    const m = /^rgba\((\d+), (\d+), (\d+), ([\d.]+)\)$/.exec(v);
    if (m) return [Number(m[1]), Number(m[2]), Number(m[3]), Number(m[4])];
    const n = parseInt(v.slice(1, 7), 16);
    return [n >> 16, (n >> 8) & 255, n & 255, 1];
  };
  const hex = (c: number[]) => `#${c.map((x) => Math.round(x).toString(16).padStart(2, '0')).join('')}`;
  for (const id of BUILTIN_LOOK_IDS) {
    const look = BUILTIN_LOOKS[id as keyof typeof BUILTIN_LOOKS];
    const v = lookToCssVars(look);
    const [r, g, b, a] = rgba(v['--look-surface']!);
    const deep = 1 - (1 - a) ** 3;
    for (const base of [0, 255]) {
      const plate = hex([r, g, b].map((x) => x * deep + base * (1 - deep)));
      for (const t of ['text', 'muted', 'heading']) assert.ok(contrastRatio(v[`--look-${t}`]!, plate) >= 4.5, `${id} ${t} over ${base}: ${contrastRatio(v[`--look-${t}`]!, plate).toFixed(2)}`);
      // HOSTILE, the marks, bars and lamps: beside their word or number, never alone.
      for (const t of ['ok', 'warn', 'danger', 'accent']) assert.ok(contrastRatio(v[`--look-${t}`]!, plate) >= (look.type.value_size >= LARGE_PX || t === 'accent' ? 3 : 4.5), `${id} ${t} over ${base}: ${contrastRatio(v[`--look-${t}`]!, plate).toFixed(2)}`);
    }
  }
});
