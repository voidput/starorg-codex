/** The game overlay's contract: its mock, and the page messages the Rust host sends. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import type { GameOverlayMessage, GameOverlayPlace, GameOverlayStatus } from '../src/lib/contract/gameOverlay.ts';
import { createGameOverlayMock } from '../src/lib/contract/mock-game-overlay.ts';
import { readCard, readDesignPage } from '../src/lib/designer/designOverlay.ts';

const json = (p: string) => JSON.parse(readFileSync(new URL(p, import.meta.url), 'utf8'));
const samples = json('../src/lib/contract/samples.gen.json') as { game_overlay_status: GameOverlayStatus; game_overlay_scenes: Record<string, GameOverlayStatus> };
const mock = (param: string | null) =>
  createGameOverlayMock(samples, param, (code, message) => {
    throw Object.assign(new Error(message), { code });
  }, (slot) => slot === 'overlay-1');
const code = (f: () => unknown) => {
  try {
    f();
  } catch (e) {
    return (e as { code: string }).code;
  }
  return null;
};

test('off by default, and every scene is one state of the page', () => {
  assert.equal(mock(null).handlers.game_overlay_status({}).state, 'off');
  for (const [name, s] of Object.entries(samples.game_overlay_scenes)) {
    assert.deepEqual(mock(name).handlers.game_overlay_status({}), s);
    assert.equal(s.reason === null, ['shown', 'preview', 'arrange'].includes(s.state), name);
  }
});

test('the mock refuses what the app refuses, and changes nothing then', () => {
  const m = mock(null).handlers;
  for (const req of [{ scale: 3 }, { opacity: 0.1 }, { design: 'panel-1' }, { fit: 'stretch' }, { sound: true }, { enabled: 'yes' }]) {
    assert.equal(code(() => m.game_overlay_set({ req: { crime_stat: true, ...req } as never })), 'invalid', JSON.stringify(req));
  }
  assert.equal(code(() => m.game_overlay_set({ req: { design: 'overlay-2' } })), 'not-found');
  assert.equal(code(() => m.game_overlay_preview({})), 'invalid');
  assert.deepEqual(m.game_overlay_status({}), samples.game_overlay_status);
  const st = m.game_overlay_set({ req: { enabled: true, design: 'overlay-1', scale: 1.5 } });
  assert.equal(st.reason, 'game-not-running');
  assert.equal(m.game_overlay_set({ req: { scale: null } }).prefs.scale, 1);
});

test('the buttons change the mock as they change the app', () => {
  const shown = mock('shown');
  const seen: GameOverlayStatus[] = [];
  const stop = shown.onChange((s) => seen.push(s));
  assert.equal(shown.handlers.game_overlay_hide({ req: { hidden: true } }).reason, 'hidden');
  assert.equal(shown.handlers.game_overlay_hide({ req: { hidden: false } }).state, 'shown');
  assert.equal(seen.length, 2);
  stop();
  assert.equal(mock('page-failed').handlers.game_overlay_retry({}).reason, 'opening');
  const kde = mock('library-missing-kde').handlers;
  assert.equal(kde.game_overlay_rule({ req: { install: true } }).rule_installed, true);
  assert.equal(kde.game_overlay_rule({ req: { install: false } }).reason, 'library-missing');
  assert.equal(code(() => mock('shown').handlers.game_overlay_rule({ req: { install: true } })), 'invalid');
});

/** Written by the Rust host's own test (game_overlay/host_tests.rs). */
test('the messages of the Rust host read with the overlay page\'s own code', () => {
  const list = json('../../fixtures/game-overlay-page.json') as GameOverlayMessage[];
  assert.deepEqual(list.map((m) => m.kind), ['hello', 'config', 'place', 'view', 'values', 'alert', 'beat', 'gone']);
  const of = (k: string) => list.find((m) => m.kind === k)!.data as never;
  const hello = of('hello') as { v: number; design: { pages: { id: string; parts: { id: string }[] }[]; panels: unknown[]; sound: boolean } };
  assert.equal(hello.v, 1);
  assert.equal(hello.design.sound, false);
  const kinds = JSON.stringify(hello.design.panels);
  for (const k of ['party', 'fleet', 'target', 'help']) assert.ok(kinds.includes(`"kind":"${k}"`), k);
  assert.equal(readDesignPage(hello.design)?.pages.length, hello.design.pages.length);
  assert.ok(readCard(of('alert')));
  const place = of('place') as GameOverlayPlace;
  const page = hello.design.pages.find((p) => p.id === place.page)!;
  for (const p of page.parts) assert.equal(place.parts[p.id]?.length, 2, p.id);
  assert.ok(place.w > 0 && place.h > 0 && place.k > 0 && place.opacity === 1);
});
