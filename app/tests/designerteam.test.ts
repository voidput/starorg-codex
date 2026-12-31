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
import { NO_TEAM, SAMPLE_TEAM, SQUAD_TOKEN, countText, emptyText, seeTeam, fitGroups, fleetRows, groupLine, helpKey, helpRows, linkView, listedRows, mySquadView, partyGroups, partyRows, percent, sinceText, squadCount, squadsOf, stripRows, targetView, teamFit, teamHidden, teamRow, toneOf, type TeamFeed } from '../src/lib/designer/team.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8')) as { relay_team: RelayTeam; relay_team_off: RelayTeam };
const real = samples.relay_team;
const of = (x: Partial<RelayTeamMember>): RelayTeamMember => ({ ...real.members.find((m) => m.name === 'Juno')!, host: false, ...x });
const src = (p: string) => readFileSync(new URL(`../src/components/designer/${p}`, import.meta.url), 'utf8');
const TEAM_FILES = ['TeamLamp', 'TeamBar', 'TeamMember', 'TeamHead', 'PartyElement', 'TargetElement', 'HelpElement', 'SquadElement'].map((f) => src(`elements/${f}.svelte`)).join('\n');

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
  assert.deepEqual(helpRows(real).map((r) => [r.name, r.place, r.left]), [['Mara · Bravo', 'Daymar', '1:40']], 'the squad beside the name');
  assert.deepEqual(helpRows(real, 100), []);
  assert.deepEqual([helpKey(real).state, helpKey(real).sub], ['ready', 'Hold: sends your place, Area18']);
  assert.deepEqual([helpKey({ ...real, help: { ...real.help, left_s: 90 } }, 5).state, helpKey({ ...real, help: { ...real.help, left_s: 90 } }, 5).sub], ['calling', '1:25 left']);
  assert.equal(helpKey(samples.relay_team_off).sub, 'Start sharing to call for help');
  // A player who shares is told why, not to start sharing.
  const off = (why_off: RelayTeam['help']['why_off']) => helpKey({ ...real, help: { ...real.help, ready: false, why_off } });
  assert.deepEqual([off('not_connected').state, off('not_connected').sub], ['off', 'Not connected to your room']);
  assert.equal(off('unsupported').sub, 'This relay does not carry calls for help');
  assert.equal(off('sign_in').sub, 'Sign in to the relay again to call for help');
  assert.equal(off('blocked').sub, 'Sharing is on but sends nothing now');
  assert.equal(off('not_sharing').sub, 'Start sharing to call for help');
  assert.equal(off(undefined).sub, 'Start sharing to call for help', 'an older build says what it said');
});

test('nothing to show says why', () => {
  const at = (link: RelayTeam['link']) => ({ state: 'ok' as const, team: { ...samples.relay_team_off, link }, at: 0 });
  assert.equal(emptyText('party', NO_TEAM, 0), 'Not connected to your team');
  // The switch that is off is named; a window that cannot read it (a display) asks.
  for (const part of ['party', 'fleet', 'target', 'squad'] as const) {
    assert.equal(emptyText(part, { ...at('off'), see: 'off' }, 0), 'See my team is off. Turn it on in Relay settings');
    assert.equal(emptyText(part, { ...at('off'), see: 'plugin_off' }, 0), 'The Telemetry relay is off. Turn it on in Settings');
    assert.equal(emptyText(part, { ...at('off'), see: 'on' }, 0), 'Not connected to your team');
    assert.equal(emptyText(part, at('off'), 0), 'Not connected to your team. Is See my team on?');
  }
  const st = (plugin: boolean, on: boolean, available = true) => seeTeam({ available, plugin, team: { on, mode: 'off', link: 'off' } });
  assert.deepEqual([st(true, true), st(true, false), st(false, false), st(true, true, false), seeTeam(null)], ['on', 'off', 'plugin_off', undefined, undefined]);
  assert.equal(emptyText('party', at('live'), 0), 'No teammates yet');
  assert.equal(emptyText('target', at('live'), 0), 'No target called');
  assert.match(emptyText('fleet', at('unsupported'), 0)!, /does not send/);
  assert.equal(emptyText('party', at('live'), 2), null);
  // Even if something came along.
  // The relay is a plugin and is not installed: every part says so, the key too.
  const none = { ...NO_TEAM, team: { ...at('live').team!, link: 'off' as const, members: [], help: { ready: false, left_s: null, place: null, system: null, why_off: 'no_plugin' as const } } };
  for (const part of ['party', 'fleet', 'target', 'help', 'squad'] as const) assert.equal(emptyText(part, none, 0), 'Needs the Telemetry relay plugin');
  assert.equal(helpKey(none.team).sub, 'Needs the Telemetry relay plugin');
  assert.equal(emptyText('party', { ...at('live'), state: 'device' }, 2), 'Not shown on this device');
  assert.equal(emptyText('party', { ...at('live'), state: 'absent' }, 2), 'Needs the relay plugin, which is not installed');
  assert.deepEqual([linkView(at('live'))!.word, linkView(at('lost'))!.word, linkView(NO_TEAM)!.word, linkView({ ...NO_TEAM, state: 'device' })], ['LIVE', 'LINK LOST', 'OFF', null]);
});

test('over the game and on a stream an empty team part draws nothing; elsewhere only with hide_empty', () => {
  const me = real.members.find((m) => m.me)!;
  const mate = real.members.find((m) => !m.me && m.row === 'ship')!;
  const room = (link: RelayTeam['link'], members: RelayTeamMember[]): RelayTeam => ({ ...real, link, count: members.length, members, fleet: members.map((_, i) => i), target: null });
  /** What the part decides, as its element works it out. */
  const party = (f: TeamFeed, o: { hide_empty?: boolean } = {}) => {
    const rows = partyRows(f.team);
    return teamHidden('party', f, emptyText('party', f, rows.length), { ...o, rows });
  };
  const fleet = (f: TeamFeed) => {
    const rows = fleetRows(f.team);
    return teamHidden('fleet', f, emptyText('fleet', f, rows.length), { rows });
  };
  const quiet = (team: RelayTeam | null, x: Partial<TeamFeed> = {}): TeamFeed => ({ state: 'ok', team, at: 0, quiet: true, ...x });
  const loud = (team: RelayTeam | null): TeamFeed => ({ state: 'ok', team, at: 0 });

  // Over the game / on a stream: no room, the relay off, connecting, lost, unsupported.
  assert.equal(party({ ...NO_TEAM, quiet: true }), true, 'no room');
  for (const link of ['off', 'connecting', 'lost', 'unsupported'] as const) assert.equal(party(quiet(room(link, [me, mate]))), true, link);
  assert.equal(party(quiet(null, { state: 'absent' })), true, 'a build without the relay');
  // Only the player in the room: hidden, with or without hide_me; a teammate who left does not count.
  assert.equal(party(quiet(room('live', [me]))), true, 'only me');
  assert.equal(party(quiet(room('live', [me, { ...mate, row: 'left' }]))), true, 'me and one who left');
  assert.equal(fleet(quiet(room('live', [{ ...me, row: 'ship', ship: 'RSI Perseus' }, { ...mate, row: 'foot' }]))), true, 'no ship but mine');
  // One teammate: shown.
  assert.equal(party(quiet(room('live', [me, mate]))), false, 'one teammate');
  assert.equal(fleet(quiet(room('live', [me, mate]))), false, 'one other ship');
  // Target, squad, help: nothing to show is nothing drawn.
  const live = quiet(room('live', [me, mate]));
  assert.equal(teamHidden('target', live, emptyText('target', live, targetView(live.team) ? 1 : 0)), true);
  assert.equal(teamHidden('target', quiet(real), emptyText('target', quiet(real), targetView(real) ? 1 : 0)), false);
  assert.equal(teamHidden('squad', live, emptyText('squad', live, 0)), true);
  assert.equal(teamHidden('help', live, emptyText('help', live, 0)), true, 'over the game its key cannot be pressed');
  assert.equal(teamHidden('help', live, emptyText('help', live, 0), { keyed: true }), false, 'where its key works it stays');

  // Cockpit screens, the Live page, paired devices: as before, the empty line unless hide_empty.
  for (const f of [loud(null), loud(room('connecting', [])), loud(room('live', [me]))]) assert.equal(party(f), false);
  assert.equal(party(loud(null), { hide_empty: true }), true);
  assert.equal(party(loud(room('connecting', [])), { hide_empty: true }), true);
  assert.equal(party(loud(room('live', [me])), { hide_empty: true }), false, 'my own row is something to show there');
  assert.equal(party({ state: 'device', team: null, at: 0 }), false, 'a paired device says why');

  // Which surfaces are quiet: the game overlay and both stream pages, never the editor, arrange or a preview.
  const app = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), 'utf8');
  assert.match(app('components/designer/DesignOverlayView.svelte'), /quiet: true/, 'the game overlay and the design stream');
  assert.match(app('PanelOverlayApp.svelte'), /quiet: true/, 'the panel stream');
  for (const p of ['components/designer/OverlayFace.svelte', 'components/designer/OverlayCanvas.svelte', 'components/designer/CustomPanel.svelte', 'lib/designer/overlayArrange.ts', 'GameOverlayApp.svelte', 'lib/stores/team.svelte.ts']) assert.doesNotMatch(app(p), /quiet: true/, p);
  // Their sample team is live and full: shown even where it were quiet.
  assert.equal(party(quiet(SAMPLE_TEAM)), false);
  // Every part decides through the one rule.
  for (const f of ['PartyElement', 'TargetElement', 'HelpElement', 'SquadElement']) assert.match(src(`elements/${f}.svelte`), /\{#if !teamHidden\(/, f);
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
    { kind: 'party', at: [0, 0, 12, 24], size: 'strip', max: 5, hide_empty: true, hide_me: true, squads: false, my_squad_first: false, my_squad_only: true, label: 'Wing' },
    { kind: 'fleet', at: [12, 0, 12, 6], size: 'compact' },
    { kind: 'squad', at: [12, 6, 12, 6], hide_empty: true, label: 'Mine' },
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
  const fleetMe = parsePanel(doc([{ kind: 'fleet', at: [0, 0, 24, 24], hide_me: true, squads: false, my_squad_only: true }]));
  assert.ok(fleetMe.ok && Object.keys(fleetMe.panel.elements[0]!).join() === 'kind,at', 'the squad options are a party\'s too');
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
  for (const f of ['PartyElement', 'TargetElement', 'TeamMember', 'SquadElement']) assert.doesNotMatch(src(`elements/${f}.svelte`), /<button|onclick/, f);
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

// ---- Squads (docs/plans/specs/relay-squads.md) ----------------------------------------------------

const feed = (team: RelayTeam) => ({ state: 'ok' as const, team, at: 0 });

test('squads: the relay\'s order, a type word and a look colour each, who you report to', () => {
  const q = squadsOf(SAMPLE_TEAM);
  assert.deepEqual(q.map((s) => [s.name, s.word, s.parent]), [['Alpha', 'command', null], ['Bravo', 'flight', 'Alpha'], ['Charlie', 'ground', null]]);
  assert.deepEqual(q.map((s) => s.colour), ['var(--look-warn)', 'var(--look-accent)', 'var(--look-ok)']);
  assert.deepEqual(Object.keys(SQUAD_TOKEN).sort(), ['command', 'flight', 'ground', 'logistics', 'support']);
  // Broken: no name, not an object, an unknown type (flight), a parent that is not there.
  const odd = { ...SAMPLE_TEAM, squads: [null, { id: 'x' }, { id: 'y', name: 'Y', type: 'navy', parent: 'gone', depth: 0 }] } as unknown as RelayTeam;
  assert.deepEqual(squadsOf(odd).map((s) => [s.id, s.type, s.parent]), [['y', 'flight', null]]);
  for (const t of [null, { ...SAMPLE_TEAM, squads: 'x' }, { ...SAMPLE_TEAM, squads: undefined }] as unknown as RelayTeam[]) assert.deepEqual(squadsOf(t), []);
  // A row knows its squad, in words too.
  const mara = partyRows(SAMPLE_TEAM).find((r) => r.name === 'Mara')!;
  assert.deepEqual([mara.squad?.name, mara.lead], ['Bravo', true]);
  assert.match(mara.say, /^Mara, Bravo flight lead, called for help:/);
});

test('a room bigger than the rows handed on, counted by the relay client: every number and the lead', () => {
  const filler = Array.from({ length: 3 }, (_, i) => ({ ...SAMPLE_TEAM.members[5]!, name: `Extra ${i}` }));
  const size: Record<string, [members: number, lead: string | null]> = { alpha: [9, 'Juno'], bravo: [6, 'Mara'], charlie: [2, 'Wren'] };
  const squads = SAMPLE_TEAM.squads!.map((q) => ({ ...q, members: size[q.id]![0], lead: size[q.id]![1] }));
  const big: RelayTeam = { ...SAMPLE_TEAM, count: 20, squads, members: [...SAMPLE_TEAM.members, ...filler] };
  const all = partyRows(big);
  const g = partyGroups(all, big, {})!;
  assert.deepEqual(g.map((x) => [x.key, x.count, x.down, x.dead]), [['alpha', 9, 0, 0], ['bravo', 6, 2, 1], ['charlie', 2, 0, 0], ['-', 3, 0, 0]]);
  assert.equal(groupLine(g[1]!), 'Bravo · flight 6: 2 down, 1 dead');
  assert.equal(squadCount(countText(big, all.length), big, all), '12 of 20 · ALPHA 9');
  const mine = mySquadView(big)!;
  assert.deepEqual([mine.lead, mine.up, mine.down, mine.members], ['Juno', 9, 0, 9]);
  // A lead with no row is named all the same.
  const charlie = { ...big, my_squad: 'charlie', members: big.members.filter((m) => m.name !== 'Sable') };
  assert.equal(mySquadView(charlie)!.lead, 'Wren');
  // Every row is down: more may be down without a row, so UP and DOWN are not said.
  const bad = { ...big, members: big.members.map((m) => ({ ...m, life: 'down' as const, life_age_s: 5 })) };
  assert.deepEqual([mySquadView(bad)!.up, mySquadView(bad)!.down], [null, null]);
  assert.deepEqual(partyGroups(partyRows(bad), bad, {})!.map((x) => [x.count, x.down]), [[9, null], [6, null], [2, null], [3, null]]);
});

test('the party by squad: yours first, "No squad" last, counts with you in them', () => {
  const all = partyRows(SAMPLE_TEAM);
  const g = partyGroups(all, SAMPLE_TEAM, {})!;
  assert.deepEqual(g.map((x) => [x.squad?.name ?? 'No squad', x.count, x.mine]), [['Alpha', 4, true], ['Bravo', 3, false], ['Charlie', 1, false], ['No squad', 1, false]]);
  assert.deepEqual(g.flatMap((x) => x.rows).length, all.length);
  // Off, or a room without squads: flat, as before.
  assert.equal(partyGroups(all, SAMPLE_TEAM, { squads: false }), null);
  assert.equal(partyGroups(partyRows(real), { ...real, squads: [] }, {}), null);
  // In the relay's order; only yours; leave me out.
  assert.deepEqual(partyGroups(all, SAMPLE_TEAM, { my_squad_first: false })!.map((x) => x.key), ['alpha', 'bravo', 'charlie', '-']);
  const other = { ...SAMPLE_TEAM, my_squad: 'charlie' };
  assert.deepEqual(partyGroups(partyRows(other), other, {})!.map((x) => x.key), ['charlie', 'alpha', 'bravo', '-']);
  assert.deepEqual(partyGroups(partyRows(other), other, { my_squad_first: false })!.map((x) => x.key), ['alpha', 'bravo', 'charlie', '-']);
  assert.deepEqual(partyGroups(all, SAMPLE_TEAM, { my_squad_only: true })!.map((x) => x.rows.map((r) => r.name)), [['Test Pilot', 'Juno', 'Pax', 'Quill']]);
  const me = partyGroups(all, SAMPLE_TEAM, { hide_me: true })!;
  assert.deepEqual([me[0]!.count, me[0]!.rows.length], [4, 3], 'the heading still counts you');
  const none = { ...SAMPLE_TEAM, my_squad: null };
  assert.deepEqual(partyGroups(partyRows(none), none, { my_squad_only: true }), []);
  // The head: the room, then yours.
  assert.equal(squadCount('9', SAMPLE_TEAM, all), '9 · ALPHA 4');
  assert.equal(squadCount('9', none, all), '9');
  // A strip: by squad, no headings.
  assert.deepEqual(stripRows(all, SAMPLE_TEAM, {}).map((r) => r.name), ['Test Pilot', 'Juno', 'Pax', 'Quill', 'Mara', 'Ibis', 'Orin', 'Sable', 'Vesper']);
  assert.deepEqual(stripRows(all, SAMPLE_TEAM, { my_squad_only: true, hide_me: true }).map((r) => r.name), ['Juno', 'Pax', 'Quill']);
});

/** The team as a stream gets it (overlay/panels.rs `stream_team`): no squads key, no place, no system. */
function streamShaped(t: RelayTeam): RelayTeam {
  const { squads: _q, my_squad: _m, ...rest } = t;
  const members = t.members.map(({ squad: _s, lead: _l, place: _p, system: _y, armistice: _a, ship_class: _c, help, ...m }) => ({ ...m, help: help ? { age_s: help.age_s, left_s: help.left_s } : null }));
  return { ...rest, members } as unknown as RelayTeam;
}

test('"My squad only" on a stream lists nobody, never the whole room', () => {
  const t = streamShaped(SAMPLE_TEAM);
  assert.ok(!('squads' in t));
  const all = partyRows(t);
  assert.equal(all.length, 9, 'the rows are there to leak');
  assert.deepEqual(partyGroups(all, t, { my_squad_only: true }), []);
  assert.deepEqual(stripRows(all, t, { my_squad_only: true }), []);
  assert.deepEqual(stripRows(all, t, { my_squad_only: true, squads: false }), [], 'not with the squads switch off either');
  const live = { state: 'ok', team: t, at: 0 } as TeamFeed;
  assert.equal(emptyText('party', live, 0, { my_squad_only: true }), 'Not shown on a stream');
  assert.equal(teamHidden('party', { ...live, quiet: true }, emptyText('party', live, 0, { my_squad_only: true }), { rows: [] }), true, 'on the stream it draws nothing');
  // Without the option a stream still lists the room, flat; in the app nothing changes.
  assert.equal(partyGroups(all, t, {}), null);
  assert.equal(stripRows(all, t, {}).length, 9);
  assert.equal(emptyText('party', { ...live, team: SAMPLE_TEAM }, 0, { my_squad_only: true }), 'No teammates yet');
});

test('a room bigger than the rows handed on: no number per squad, rather than a wrong one', () => {
  // 20 in the room, 12 handed on (the urgent first): Alpha's members among them say nothing of Alpha.
  const filler = Array.from({ length: 3 }, (_, i) => ({ ...SAMPLE_TEAM.members[5]!, name: `Extra ${i}` }));
  const big: RelayTeam = { ...SAMPLE_TEAM, count: 20, members: [...SAMPLE_TEAM.members, ...filler] };
  assert.equal(big.members.length, 12);
  const all = partyRows(big);
  const g = partyGroups(all, big, {})!;
  assert.deepEqual(g.map((x) => [x.key, x.count, x.down, x.dead]), [['alpha', null, null, null], ['bravo', null, null, null], ['charlie', null, null, null], ['-', null, null, null]]);
  assert.deepEqual(g.map((x) => x.rows.length), [7, 3, 1, 1], 'the rows themselves all stay');
  assert.deepEqual(g.map(groupLine), ['Alpha · command', 'Bravo · flight', 'Charlie · ground', 'No squad']);
  assert.ok(!g.map(groupLine).some((l) => /\d/.test(l)));
  // The head: the room's count, without "ALPHA n".
  assert.equal(countText(big, all.length), '12 of 20');
  assert.equal(squadCount(countText(big, all.length), big, all), '12 of 20');
  // My squad: name, type and the lead it knows; no UP or DOWN.
  const v = mySquadView(big)!;
  assert.deepEqual([v.squad.name, v.lead, v.up, v.down, v.members], ['Alpha', 'Juno', null, null, null]);
  assert.match(src('elements/SquadElement.svelte'), /\{#if v\.up !== null && v\.down !== null\}<span class="cp-tm-squad-counts"/, 'the part draws no counts then');
  // Everyone handed on: the numbers as before.
  assert.equal(partyGroups(partyRows(SAMPLE_TEAM), SAMPLE_TEAM, {})![0]!.count, 4);
});

test('a call for help on a stream has no place, and says none: it is kept back, not unknown', () => {
  const call = (help: object) => helpRows({ ...SAMPLE_TEAM, members: [{ ...SAMPLE_TEAM.members[0]!, help }] } as RelayTeam)[0]!.place;
  assert.equal(helpRows(streamShaped(SAMPLE_TEAM))[0]!.place, '');
  assert.equal(call({ age_s: 20, left_s: 100 }), '');
  // The app's own answer: a real null still reads as not known.
  assert.equal(call({ age_s: 20, left_s: 100, place: null, system: null }), 'Place not known');
  assert.equal(call({ age_s: 20, left_s: 100, place: null, system: 'Stanton' }), 'Stanton');
  assert.equal(call({ age_s: 20, left_s: 100, place: 'Daymar', system: 'Stanton' }), 'Daymar');
});

test('what fits with headings: the others fold to a line; who is down stays longest', () => {
  const g = partyGroups(partyRows(SAMPLE_TEAM), SAMPLE_TEAM, {})!;
  const m = { headH: 20, rowH: 30, lineH: 20, gap: 0 };
  // Roomy: all of it.
  const roomy = fitGroups(g, { ...m, h: 4 * 20 + 9 * 30 });
  assert.deepEqual([roomy.more, roomy.groups.every((x) => !x.folded)], [0, true]);
  // Tight: the others fold from the last; Bravo keeps its three down rows.
  const tight = fitGroups(g, { ...m, h: 4 * 20 + 7 * 30 });
  assert.deepEqual(tight.groups.map((x) => [x.group.key, x.folded, x.rows.length]), [['alpha', false, 4], ['bravo', false, 3], ['charlie', true, 0], ['-', true, 0]]);
  assert.equal(tight.more, 0, 'a folded squad is said by its line');
  assert.equal(groupLine(tight.groups[2]!.group), 'Charlie · ground 1');
  assert.equal(groupLine(g[1]!), 'Bravo · flight 3: 2 down, 1 dead');
  // Tighter: rows that are well go from the end before anyone down does; "+N more" counts them.
  const tighter = fitGroups(g, { ...m, h: 4 * 20 + 5 * 30 + 20 });
  const rows = (k: string) => tighter.groups.find((x) => x.group.key === k)?.rows.map((r) => r.name);
  assert.deepEqual(rows('alpha'), ['Test Pilot', 'Juno']);
  assert.deepEqual(rows('bravo'), ['Mara', 'Ibis', 'Orin']);
  assert.ok(tighter.groups.find((x) => x.group.key === 'bravo')!.folded);
  assert.equal(tighter.more, 2);
  assert.equal(tighter.more + tighter.groups.reduce((n, x) => n + x.rows.length, 0) + tighter.groups.filter((x) => x.folded).reduce((n, x) => n + x.group.rows.length - x.rows.length, 0), 9);
  // At most `max` rows.
  const capped = fitGroups(g, { ...m, h: 2000, max: 3 });
  assert.ok(capped.groups.reduce((n, x) => n + x.rows.length, 0) <= 3);
  assert.deepEqual(capped.groups.flatMap((x) => x.rows.map((r) => r.name)), ['Mara', 'Ibis', 'Orin'], 'who is down before who is well');
});

test('the fleet goes by squad; My squad says what it is, or why not', () => {
  assert.deepEqual(fleetRows(SAMPLE_TEAM).map((r) => [r.name, r.squad?.name]), [['Juno', 'Alpha'], ['Test Pilot', 'Alpha']]);
  const v = mySquadView(SAMPLE_TEAM)!;
  assert.deepEqual([v.squad.name, v.squad.parent, v.lead, v.up, v.down, v.members], ['Alpha', null, 'Juno', 4, 0, 4]);
  const bravo = mySquadView({ ...SAMPLE_TEAM, my_squad: 'bravo' })!;
  assert.deepEqual([bravo.squad.parent, bravo.lead, bravo.up, bravo.down], ['Alpha', 'Mara', 0, 3]);
  assert.equal(emptyText('squad', feed(SAMPLE_TEAM), 1), null);
  assert.equal(emptyText('squad', feed({ ...SAMPLE_TEAM, my_squad: null }), 0), 'You are in no squad');
  assert.equal(emptyText('squad', feed({ ...SAMPLE_TEAM, my_squad: null, me: null }), 0), 'Start sharing to see your squad', 'only receiving: the room does not know who this is');
  assert.equal(emptyText('squad', feed({ ...SAMPLE_TEAM, squads: [] }), 0), 'This room has no squads');
  assert.equal(emptyText('squad', feed({ ...SAMPLE_TEAM, squads: undefined }), 0), 'Not shown on a stream');
  assert.equal(emptyText('squad', NO_TEAM, 0), 'Not connected to your team');
});
