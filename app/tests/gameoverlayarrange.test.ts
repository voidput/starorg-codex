// Arrange on screen, on the page's side (docs/plans/specs/game-overlay.md): the shared fixture
// (fixtures/game-overlay-arrange.json), the canvas of the monitor's shape, what the overlay's window
// reads, saving what it hands over, and the words of the app.
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { test } from 'node:test';
import type { ArrangeEnd, ArrangeStart, GameOverlayArrangeMessage, GameOverlayMessage, GameOverlayStatus } from '../src/lib/contract/gameOverlay.ts';
import { ARRANGE_IDLE_S, ARRANGE_WARN_S, createGameOverlayMock } from '../src/lib/contract/mock-game-overlay.ts';
import { ArrangeTrack, saveArrangement, type ArrangeStore } from '../src/lib/designer/arrangeSave.ts';
import { EMPTY_GAME_OVERLAY, gameOverlayPage, type GameOverlayView } from '../src/lib/designer/gameOverlayPage.ts';
import { emptyLayouts, type LayoutsParts, type LoadedLayouts } from '../src/lib/designer/layouts.ts';
import { partGroups } from '../src/lib/designer/partList.ts';
import { LIMITS, arrangeKit, readStart, screenCanvas, toScreen, typeOnScreen } from '../src/lib/designer/overlayArrange.ts';
import { MAX_OVERLAYS, OVERLAY_SLOTS, blankOverlay, overlayScale, parseOverlay, type OverlayDesign, type OverlaySlot } from '../src/lib/designer/overlayDesigns.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { itemChange } from '../src/lib/designer/saveFlow.ts';
import { arrangeButton, arrangeEnded, gameOverlayLine } from '../src/lib/gameOverlayCard.ts';

const json = (p: string) => JSON.parse(readFileSync(new URL(p, import.meta.url), 'utf8'));
interface Case { name: string; design: { w: number; h: number }; monitor: { w: number; h: number }; k: number; limit: number; rect: [number, number, number, number]; canvas: { w: number; h: number }; part: number[]; type_before: number; type_after: number }
const FIX = json('../../fixtures/game-overlay-arrange.json') as { requests: Record<string, unknown>; to_page: GameOverlayMessage[]; to_main: GameOverlayArrangeMessage[]; ends: ArrangeEnd[]; screen: Case[]; status: Partial<GameOverlayStatus>[] };
const START = FIX.to_page.find((m) => m.kind === 'arrange')!.data as ArrangeStart;
const samples = json('../src/lib/contract/samples.gen.json') as { game_overlay_status: GameOverlayStatus; game_overlay_scenes: Record<string, GameOverlayStatus> };

// ---- The canvas ---------------------------------------------------------------------------------

test('the canvas takes the monitor’s shape and each part stays where it shows: the shared cases', () => {
  // The cases are for a look's type growing 2.2 times at most; the code reads that from overlayScale.
  const scale = (d: { w: number; h: number }) => Math.max(1, Math.min(2.2, Math.min(d.w, d.h) / 1080));
  for (const c of FIX.screen) {
    const lim = { w: [320, c.limit], h: [180, c.limit], type: 2.2 } as const;
    const canvas = screenCanvas(c.design, c.monitor, c.k, lim);
    assert.deepEqual(canvas, c.canvas, c.name);
    const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 0.02, `${c.name}: ${a} and ${b}`);
    near((scale(canvas) * c.monitor.w) / canvas.w, c.type_after);
    near(Math.min(2.2, overlayScale(c.design)) * c.k, c.type_before);
    const d: OverlayDesign = { ...blankOverlay('overlay-1'), ...c.design, pages: [{ id: 'p', name: 'P', parts: [{ id: 'x', panel: 'builtin-speed', x: 0, y: 0, w: 0.5, h: 0.5, effect: 'fade' }] }] };
    const p = toScreen(d, { monitor: { name: null, ...c.monitor }, k: c.k, rects: { p: { x: c.rect } } }).pages[0]!.parts[0]!;
    [p.x, p.y, p.w, p.h].forEach((v, i) => assert.ok(Math.abs(v - c.part[i]!) < 1e-4, c.name));
  }
});

test('any monitor and size give a canvas a design can have, and type of the size it showed where one can', () => {
  let kept = 0;
  let all = 0;
  for (const design of [{ w: 1920, h: 1080 }, { w: 2560, h: 1440 }, { w: 3840, h: 2160 }, { w: 1080, h: 1920 }, { w: 320, h: 180 }]) {
    for (const monitor of [{ w: 4096, h: 1728 }, { w: 1920, h: 1080 }, { w: 1280, h: 800 }, { w: 1440, h: 2560 }, { w: 7680, h: 2160 }]) {
      for (const scale of [0.25, 1, 2]) {
        const k = Math.min(monitor.w / design.w, monitor.h / design.h) * scale;
        const c = screenCanvas(design, monitor, k);
        const words = JSON.stringify([design, monitor, scale, c]);
        const read = parseOverlay({ ...blankOverlay('overlay-1'), ...c })!.design;
        assert.deepEqual([read.w, read.h], [c.w, c.h], words);
        assert.ok(Math.abs(c.w / c.h / (monitor.w / monitor.h) - 1) < 0.004, words);
        const before = overlayScale(design) * k;
        const after = typeOnScreen(c, monitor);
        all++;
        if (Math.abs(after / before - 1) < 0.02) kept++;
        else assert.ok([c.w, c.h].some((v, i) => v === (i ? LIMITS.h : LIMITS.w)[1] || v === (i ? LIMITS.h : LIMITS.w)[0]), `${words}: ${before} to ${after}`);
      }
    }
  }
  assert.ok(kept > all / 3, `${kept} of ${all}`);
});

test('an arrangement is on its own canvas already: arranging it again moves nothing', () => {
  const d = toScreen(parseOverlay(START.kit.design)!.design, START);
  const k = START.monitor.w / d.w;
  const rects = Object.fromEntries(d.pages.map((p) => [p.id, Object.fromEntries(p.parts.map((x) => [x.id, [x.x * d.w * k, x.y * d.h * k, x.w * d.w * k, x.h * d.h * k] as [number, number, number, number]]))]));
  assert.deepEqual(toScreen(d, { monitor: START.monitor, k, rects }), d);
});

// ---- What the window reads ----------------------------------------------------------------------

test('the window reads the host’s message into the design it works on', () => {
  const a = readStart(START)!;
  assert.deepEqual([a.session, a.keys, a.inObs, a.page, a.draft], [7, true, 'on', 0, null]);
  assert.deepEqual([a.start.w, a.start.h, a.start.id], [2560, 1080, 'overlay-2']);
  const saved = (FIX.requests.game_overlay_arrange_save as { design: unknown }).design as OverlayDesign;
  const beat = (FIX.requests.game_overlay_arrange_beat as { draft: OverlayDesign | null }[])[1]!.draft!;
  assert.deepEqual(a.start, parseOverlay(saved)!.design, 'nothing moved: what Save would send');
  assert.deepEqual(a.catalogue, START.kit.catalogue);
  assert.equal(a.largerType, false);
  assert.deepEqual(readStart({ ...START, draft: beat })!.draft, parseOverlay(beat)!.design);
  assert.equal(readStart({ ...START, draft: { ...beat, w: 1920 } })!.draft, null, 'kept from another canvas');
  assert.equal(readStart({ ...START, page: 'foot' })!.page, 1);
  const half = { ...START, k: 0.8 };
  assert.equal(readStart(half)!.largerType, typeOnScreen(readStart(half)!.start, START.monitor) > 0.81);
});

test('a message that is not one starts nothing', () => {
  for (const bad of [null, 1, {}, { ...START, session: '7' }, { ...START, k: 0 }, { ...START, monitor: { w: 0, h: 5 } }, { ...START, kit: null }, { ...START, kit: { ...START.kit, v: 2 } }, { ...START, kit: { ...START.kit, design: { kind: 'other' } } }]) assert.equal(readStart(bad), null, JSON.stringify(bad)?.slice(0, 60));
  const a = readStart({ ...START, kit: { ...START.kit, panels: { 'a b': {}, x: 'no' }, looks: { y: 3 }, catalogue: [null, { ref: 5 }, { ref: 'ok', name: 'Ok', cells: [2, 2] }] } })!;
  assert.deepEqual([a.panels, a.looks, a.catalogue], [{}, {}, [{ ref: 'ok', name: 'Ok', from: '', cells: [2, 2] }]]);
});

test('the kit holds the player’s panels and reads back; one too large keeps what the overlay uses', () => {
  const speed = BUILTIN_PANELS['builtin-speed']!;
  const own = { mine: { panel: { ...speed, name: 'Mine' } }, other: { panel: { ...speed, name: 'Other' } } };
  const d = blankOverlay('overlay-2');
  d.pages[0]!.parts.push({ id: 'a', panel: 'mine', x: 0, y: 0, w: 0.2, h: 0.2, effect: 'fade' });
  const kit = arrangeKit(d, { own, panels: own, looks: {}, packs: [] }, 'off');
  assert.deepEqual(Object.keys(kit.panels), ['mine', 'other']);
  assert.deepEqual(kit.catalogue.slice(0, 3).map((c) => [c.ref, c.name, c.from]), [[null, 'Alerts in words', 'cards, only while an alert shows'], ['mine', 'Mine', 'yours'], ['other', 'Other', 'yours']]);
  assert.equal(kit.catalogue.length, 3 + Object.keys(BUILTIN_PANELS).length);
  const a = readStart({ ...START, kit })!;
  assert.deepEqual([a.panels.mine!.panel.name, a.start.pages[0]!.parts.length, a.inObs], ['Mine', 1, 'off']);
  assert.deepEqual(partGroups(a.catalogue).slice(0, 2).map((g) => [g.name, g.rows.length]), [['Alerts', 1], ['Your panels', 2]]);
  const big = { ...own, other: { panel: { ...speed, name: 'Other', pad: 'x'.repeat(2_000_000) } as typeof speed } };
  const small = arrangeKit(d, { own: big, panels: big, looks: {}, packs: [] }, 'off');
  assert.deepEqual([Object.keys(small.panels), small.catalogue.some((c) => c.ref === 'other'), small.catalogue.some((c) => c.ref === 'builtin-speed')], [['mine'], false, true]);
});

// ---- The page's messages ------------------------------------------------------------------------

test('while arranging the overlay is not drawn, its messages change nothing, and hello ends it too', () => {
  const page = json('../../fixtures/game-overlay-page.json') as GameOverlayMessage[];
  const of = (k: string) => page.find((m) => m.kind === k)!;
  const mode = (k: string) => FIX.to_page.filter((m) => m.kind === k);
  let v: GameOverlayView = EMPTY_GAME_OVERLAY;
  const alerts: string[] = [];
  const take = gameOverlayPage((x) => (v = x), () => 1, (a) => alerts.push(a.rule));
  for (const k of ['hello', 'place', 'view']) take(of(k));
  for (const k of ['arrange-idle', 'arrange-saved']) take(mode(k)[0]);
  assert.equal(v.arrange, null, 'nothing of it before it started');
  take(mode('arrange')[0]);
  assert.deepEqual([v.design, v.place, v.arrange!.start], [null, null, START]);
  for (const k of ['place', 'view', 'values', 'alert', 'beat']) take(of(k));
  assert.deepEqual([v.design, v.place, alerts], [null, null, []]);
  const start = v.arrange!.start;
  take(mode('arrange-idle')[0]);
  assert.equal(v.arrange!.idle, 30);
  take(mode('arrange-idle')[1]);
  assert.equal(v.arrange!.idle, null);
  take(mode('arrange-saved')[0]);
  assert.equal(v.arrange!.refused!.why, 'conflict');
  assert.equal(v.arrange!.start, start, 'the same start: the layer stays');
  take(mode('arrange-end')[0]);
  assert.equal(v.arrange, null);
  take(mode('arrange')[0]);
  take(of('hello'));
  assert.equal(v.arrange, null);
  assert.ok(v.design);
  take(mode('arrange')[0]);
  take(of('gone'));
  assert.deepEqual([v.arrange, v.design], [null, null]);
});

test('the layer beats, ends with Esc before anything else hears it, and calls three commands only', () => {
  const file = (f: string) => readFileSync(new URL(`../src/components/designer/${f}`, import.meta.url), 'utf8');
  const src = file('ArrangeLayer.svelte');
  const bar = file('ArrangeBar.svelte');
  // Build on screen's plates: the drawer, the inspector and their frame.
  const plates = ['ArrangeDrawer.svelte', 'ArrangeInspector.svelte', 'ArrangePlate.svelte'].map(file).join('\n');
  const all = src + bar + plates;
  assert.deepEqual([...new Set([...all.matchAll(/gameOverlayApi\.(\w+)/g)].map((m) => m[1]))].sort(), ['arrangeBeat', 'arrangeEnd', 'arrangeSave']);
  assert.match(src, /addEventListener\('keydown', key, true\)/);
  // Of the relay only whether the player is in a room, for the parts drawer (partConditions.ts): the
  // event's connection, never the teammates, the relay's commands or its store.
  assert.equal(all.split('t.onRelay(').length, 2, 'one listener');
  const rest = all.replaceAll('t.onRelay(', '').replaceAll('factsFromRelay', '');
  for (const no of ['team.hold', 'relay', 'Relay', 'alertSound', 'designer.change', '<textarea', 'class="flex', 'contenteditable']) assert.ok(!rest.includes(no), no);
  // One text field: the drawer's search, shown only where keys reach the window. The inspector has
  // checkboxes and radios only.
  const inputs = [...all.matchAll(/<input[^>]*>/g)].map((m) => /type="(\w+)"/.exec(m[0])?.[1]);
  assert.deepEqual(inputs.filter((t) => t !== 'checkbox' && t !== 'radio'), ['search']);
  assert.match(file('ArrangeDrawer.svelte'), /\{#if keys\}\s*<div class="find">/);
  // Only the player starts it: Build on screen, New overlay on screen on the Game overlay page, and
  // the player's own global key (docs/plans/specs/hotkeys.md).
  const dir = new URL('../src/', import.meta.url);
  const starts = (readdirSync(dir, { recursive: true }) as string[]).filter((f) => /\.(ts|svelte)$/.test(f) && /gameOverlay\.(arrange|buildNew|buildChosen)\(|gameOverlayApi\.arrange\(/.test(readFileSync(new URL(f, dir), 'utf8')));
  assert.deepEqual(starts.sort(), ['components/designer/ArrangeButton.svelte', 'components/settings/GameOverlaySection.svelte', 'lib/stores/gameOverlay.svelte.ts', 'lib/stores/hotkeys.svelte.ts']);
});

// ---- Saving -------------------------------------------------------------------------------------

/** A store over a document in memory, as store.svelte.ts keeps one; `stale`: another window saved first. */
function store(designs: Partial<Record<OverlaySlot, OverlayDesign>>, stale?: (l: LoadedLayouts) => LoadedLayouts): ArrangeStore & { data: LoadedLayouts; saves: number } {
  let left = stale;
  const s = {
    data: { ...emptyLayouts(), overlayDesigns: designs } as LoadedLayouts,
    panels: {},
    looks: {},
    saves: 0,
    change: (edit: (l: LayoutsParts) => LayoutsParts, unchanged: (l: LoadedLayouts) => boolean, force: boolean) =>
      itemChange(
        {
          data: () => s.data,
          save: async (next) => {
            if (left) {
              s.data = left(s.data);
              left = undefined;
              throw { code: 'stale', message: 'changed' };
            }
            s.saves++;
            s.data = { ...s.data, ...next } as LoadedLayouts;
          },
        },
        edit,
        unchanged,
        force,
      ),
  };
  return s;
}
const base = parseOverlay(START.kit.design, 'overlay-2')!.design;
const SAVE = (FIX.to_main[0] as { data: { session: number; slot: string; design: unknown; copy: boolean; force: boolean } }).data;
const arrangedNow = parseOverlay(SAVE.design, 'overlay-2')!.design;
const began = { session: 7, slot: 'overlay-2', base };

test('Save writes the arrangement into its place, through the store', async () => {
  const s = store({ 'overlay-2': base });
  const r = await saveArrangement(s, SAVE, began);
  assert.deepEqual([r.outcome, r.name, s.saves], [{ ok: true, slot: 'overlay-2' }, 'Mine', 1]);
  assert.deepEqual(s.data.overlayDesigns['overlay-2'], arrangedNow);
});

test('with the stream overlay off, OBS is worth a word only when the shape changes', () => {
  const kit = (in_obs: unknown, design = START.kit.design) => readStart({ ...START, kit: { ...START.kit, design, in_obs } })!;
  const { start } = kit(null);
  assert.notDeepEqual([start.w, start.h], [base.w, base.h]);
  const shaped = { ...base, w: start.w, h: start.h };
  const now = { w: start.w, h: start.h };
  const same = readStart({ ...START, monitor: { ...START.monitor, ...now }, kit: { ...START.kit, design: shaped, in_obs: 'off' }, k: 1 })!;
  assert.deepEqual([same.start.w, same.start.h], [start.w, start.h]);
  assert.deepEqual([kit('on').inObs, kit('off').inObs, same.inObs, kit(null).inObs, kit(undefined).inObs, kit('x').inObs], ['on', 'off', null, null, null, null]);
});

test('a save that outlives the arranging leaves nothing to offer; one that fails does', async () => {
  const run = async (designs: Partial<Record<OverlaySlot, OverlayDesign>>) => {
    const s = store(designs);
    const t = new ArrangeTrack();
    t.begin(7, 'overlay-2', base, false);
    const saving = t.save(s, SAVE);
    const offer = t.ended('overlay-2', true);
    return { t, s, ok: (await saving).outcome.ok, offer: await offer };
  };
  const done = await run({ 'overlay-2': base });
  assert.deepEqual([done.ok, done.offer], [true, false]);
  // Nothing of the old base is left: an arranging that goes on starts from what is saved.
  done.t.begin(8, 'overlay-2', arrangedNow, true);
  assert.ok((await done.t.save(done.s, { ...SAVE, session: 8 })).outcome.ok);
  const failed = await run({ 'overlay-2': { ...base, name: 'Changed' } });
  assert.deepEqual([failed.ok, failed.offer], [false, true]);
  failed.t.begin(8, 'overlay-2', failed.s.data.overlayDesigns['overlay-2']!, true);
  assert.equal((await failed.t.save(failed.s, { ...SAVE, session: 8 })).outcome.ok, false, 'still made from the old one');
});

test('a save the host gave up on is no conflict for the next one', async () => {
  const s = store({ 'overlay-2': base });
  const t = new ArrangeTrack();
  t.begin(7, 'overlay-2', base, false);
  assert.ok((await t.save(s, SAVE)).outcome.ok);
  assert.ok((await t.save(s, { ...SAVE, design: { ...(SAVE.design as object), name: 'Again' } })).outcome.ok);
  assert.equal(await t.ended('overlay-2', true), true);
});

test('Save as a copy leaves the original and takes the first free place; with none it says so', async () => {
  const s = store({ 'overlay-1': { ...base, id: 'overlay-1', name: 'One' }, 'overlay-2': base });
  const r = await saveArrangement(s, { ...SAVE, copy: true }, began);
  assert.deepEqual(r.outcome, { ok: true, slot: 'overlay-3' });
  assert.deepEqual(s.data.overlayDesigns['overlay-2'], base);
  assert.equal(s.data.overlayDesigns['overlay-3']!.w, 2560);
  assert.notEqual(r.name, 'Mine');
  assert.equal(s.data.overlayDesigns['overlay-3']!.name, r.name);
  const full = store(Object.fromEntries(OVERLAY_SLOTS.map((x) => [x, { ...base, id: x }])));
  const no = await saveArrangement(full, { ...SAVE, copy: true }, began);
  assert.ok(!no.outcome.ok && no.outcome.why === 'full' && no.outcome.message.includes(String(MAX_OVERLAYS)));
  assert.equal(full.saves, 0);
});

test('a design changed meanwhile is a conflict, here or in another window, until it is forced', async () => {
  const changed = { ...base, name: 'Changed' };
  const here = store({ 'overlay-2': changed });
  const a = await saveArrangement(here, SAVE, began);
  assert.ok(!a.outcome.ok && a.outcome.why === 'conflict');
  assert.equal(here.saves, 0);
  const there = store({ 'overlay-2': base }, (l) => ({ ...l, overlayDesigns: { 'overlay-2': changed } }));
  const b = await saveArrangement(there, SAVE, began);
  assert.ok(!b.outcome.ok && b.outcome.why === 'conflict');
  assert.deepEqual(there.data.overlayDesigns['overlay-2'], changed);
  assert.deepEqual((await saveArrangement(there, { ...SAVE, force: true }, began)).outcome, { ok: true, slot: 'overlay-2' });
  assert.deepEqual(there.data.overlayDesigns['overlay-2'], arrangedNow);
  // Another overlay changed: saved over the new file.
  const other = store({ 'overlay-2': base }, (l) => ({ ...l, overlayDesigns: { ...l.overlayDesigns, 'overlay-1': { ...changed, id: 'overlay-1' } } }));
  assert.ok((await saveArrangement(other, SAVE, began)).outcome.ok);
  assert.equal(other.data.overlayDesigns['overlay-1']!.name, 'Changed');
});

test('what is not the design this window handed out is never saved', async () => {
  for (const [m, by] of [
    [{ ...SAVE, design: { kind: 'other' } }, began],
    [{ ...SAVE, design: { ...(SAVE.design as object), pages: [{ id: 'p', name: 'P', parts: [{ id: 'x' }] }] } }, began],
    [{ ...SAVE, session: 8 }, began],
    [{ ...SAVE, slot: 'overlay-3' }, began],
    [SAVE, null],
  ] as const) {
    const s = store({ 'overlay-2': base });
    const r = await saveArrangement(s, m, by);
    assert.ok(!r.outcome.ok && r.outcome.why === 'error' && r.outcome.message.length > 10);
    assert.equal(s.saves, 0);
  }
  const broken = store({ 'overlay-2': base });
  broken.change = () => Promise.reject({ code: 'io', message: 'The disk is full.' });
  assert.deepEqual((await saveArrangement(broken, SAVE, began)).outcome, { ok: false, why: 'error', message: 'Not saved: The disk is full.' });
});

test('a pack’s panel that was added is copied into the player’s own', async () => {
  const s = store({ 'overlay-2': base });
  (s as { panels: unknown }).panels = { 'pack-x': { panel: { ...BUILTIN_PANELS['builtin-speed']!, name: 'From a pack' } } };
  const d = structuredClone(arrangedNow);
  d.pages[0]!.parts.push({ id: 'new', panel: 'pack-x', x: 0, y: 0, w: 0.1, h: 0.1, effect: 'fade' });
  const r = await saveArrangement(s, { ...SAVE, design: d }, began);
  assert.deepEqual([r.outcome.ok, r.copied], [true, ['From a pack']]);
  const ref = s.data.overlayDesigns['overlay-2']!.pages[0]!.parts.at(-1)!.panel!;
  assert.ok(s.data.panels[ref]);
});

// ---- The app's words and the mock ---------------------------------------------------------------

test('every end is said once, and offers what was not saved', () => {
  assert.equal(FIX.ends.length, 15);
  for (const why of FIX.ends) {
    const kept = arrangeEnded(why, true);
    assert.match(kept!, /kept until you close the app/, why);
    const text = arrangeEnded(why, false);
    assert.equal(text === null, ['saved', 'cancel', 'esc', 'editor', 'stopped'].includes(why), why);
  }
});

test('the button continues what was kept, stops what goes on, and waits for another overlay', () => {
  const s = { ...samples.game_overlay_status, ...FIX.status[0] };
  assert.deepEqual(arrangeButton(s, 'overlay-2'), { label: 'Build on screen', stops: false, off: null });
  assert.equal(arrangeButton(null, null).label, 'Build on screen');
  const on = { ...s, state: 'arrange', reason: null, ...FIX.status[1] } as GameOverlayStatus;
  assert.equal(arrangeButton(on, 'overlay-2').stops, true);
  assert.ok(arrangeButton(on, 'overlay-1').off);
  assert.equal(arrangeButton({ ...s, ...FIX.status[3] }, 'overlay-2').label, 'Build on screen (continue)');
  assert.equal(arrangeButton(on, 'overlay-2').label, 'Stop building');
  const line = gameOverlayLine({ ...on, arrange: { ...on.arrange!, idle_left_s: 12 } }, { design: 'Mine', monitor: 'DP-2' });
  assert.equal(line.text, 'Mine on DP-2. Save or Cancel on the bar. It ends in 12 s without input.');
  assert.equal(gameOverlayLine({ ...on, arrange: { ...on.arrange!, phase: 'starting' } }, { design: null, monitor: null }).label, 'Opening');
});

test('the mock plays the host: a save goes to the app and back, a wrong session does nothing', () => {
  const m = createGameOverlayMock(samples, 'shown', (code, message) => {
    throw Object.assign(new Error(message), { code });
  });
  const main: GameOverlayArrangeMessage[] = [];
  m.onArrange((x) => main.push(x));
  const { kit } = START;
  const h = m.handlers;
  assert.throws(() => h.game_overlay_arrange_beat({ req: { session: 1, active: false, draft: null } }), 'not while nothing is arranged');
  const s = h.game_overlay_arrange({ req: { slot: 'overlay-1', kit, resume: false } }).arrange!.session;
  assert.throws(() => h.game_overlay_arrange({ req: { slot: 'overlay-1', kit, resume: false } }));
  assert.throws(() => h.game_overlay_preview({}));
  h.game_overlay_arrange_beat({ req: { session: s, active: true, draft: SAVE.design } });
  h.game_overlay_arrange_save({ req: { session: s, design: SAVE.design, copy: false, force: false, open: true } });
  assert.equal(h.game_overlay_status({}).arrange!.phase, 'saving');
  assert.equal(h.game_overlay_arrange_saved({ req: { session: s, outcome: { ok: false, why: 'full', message: 'x' } } }).arrange!.phase, 'on');
  assert.throws(() => h.game_overlay_arrange_end({ req: { session: s + 1, why: 'esc' } }));
  h.game_overlay_arrange_end({ req: { session: s, why: 'esc' } });
  assert.deepEqual(main.map((x) => x.kind), ['save', 'ended']);
  assert.equal((main[0]!.data as { open: boolean }).open, true, 'Save and open goes to the app as asked');
  assert.deepEqual(main[1]!.data, { slot: 'overlay-1', why: 'esc', draft: true });
  assert.equal(h.game_overlay_status({}).arrange_draft, 'overlay-1');
  const t = h.game_overlay_arrange({ req: { slot: 'overlay-1', kit, resume: true } }).arrange!.session;
  assert.equal(h.game_overlay_arrange_stop({}).arrange, null);
  assert.ok(t > s && ARRANGE_IDLE_S === START.idle_s && ARRANGE_WARN_S === 30);
  // Open in editor without a save: nothing is kept.
  const u = h.game_overlay_arrange({ req: { slot: 'overlay-1', kit, resume: false } }).arrange!.session;
  h.game_overlay_arrange_beat({ req: { session: u, active: true, draft: SAVE.design } });
  h.game_overlay_arrange_end({ req: { session: u, why: 'editor' } });
  assert.deepEqual(main.at(-1)!.data, { slot: 'overlay-1', why: 'editor', draft: false });
  assert.equal(h.game_overlay_status({}).arrange_draft, null);
});
