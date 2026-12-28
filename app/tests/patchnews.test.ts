// Home's "What changed this patch" (lib/patchNews.ts): its words from the contract samples, and
// "Hide until the next build" per channel.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { changeText, hidePatchNews, newsHeadline, notComparedText, patchNewsHidden, priceFigure, rowSummary, PATCH_NEWS_KEY, type HideStore } from '../src/lib/patchNews.ts';
import type { PatchNews } from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const ready = samples.patch_news as PatchNews;

function memory(): HideStore & { data: Map<string, string> } {
  const data = new Map<string, string>();
  return { data, getItem: (k) => data.get(k) ?? null, setItem: (k, v) => void data.set(k, v) };
}

test('the samples cover every state', () => {
  assert.equal(ready.state, 'ready');
  assert.equal(samples.patch_news_not_read.state, 'not-read');
  assert.equal(samples.patch_news_no_earlier.state, 'no-earlier');
});

test('a changed value reads old to new, with the change in percent', () => {
  const [speed, loadout] = ready.rows[0].changes;
  assert.equal(changeText(speed), '200 m/s to 210 m/s (+5%)');
  assert.equal(changeText(loadout), '2x to 1x');
  assert.equal(changeText({ ...loadout, old: null }), 'new: 1x');
  assert.equal(changeText({ ...loadout, new: null }), 'gone (was 2x)');
  assert.equal(changeText({ ...speed, percent: -12.4 }), '200 m/s to 210 m/s (-12%)');
});

test('each row closes to one line', () => {
  assert.equal(rowSummary(ready.rows[0]), '2 changes: SCM speed, Filler Shield');
  assert.equal(rowSummary(ready.rows[3]), 'No longer in the game files');
  assert.equal(rowSummary({ ...ready.rows[3], state: 'added' }), 'New in the game files');
  const many = { ...ready.rows[0], changes: ['A', 'B', 'C', 'D', 'E'].map((label) => ({ ...ready.rows[0].changes[0], label })) };
  assert.equal(rowSummary(many), '5 changes: A, B, C and 2 more');
});

test('a shop price change is one short figure beside the line, not in it', () => {
  const [, shield, cooler] = ready.rows;
  assert.equal(priceFigure(cooler), 'Shop price -6%');
  assert.equal(rowSummary(cooler), '', 'a price alone: the figure says it');
  assert.equal(priceFigure(shield), 'Shop price +8%');
  assert.doesNotMatch(rowSummary(shield), /price/i);
  assert.equal(priceFigure(ready.rows[0]), null);
  const price = shield.changes.find((c) => c.part === 'price')!;
  assert.equal(changeText(price), '12,000 aUEC to 12,960 aUEC (+8%)');
  assert.equal(priceFigure({ ...shield, changes: [{ ...price, percent: 0.2 }] }), 'Shop price +1%');
});

test('the headline names both builds, or says why there is nothing', () => {
  assert.equal(newsHeadline(ready), `${ready.build} compared with ${ready.from}: 4 changed among your 3 ships and 12 blueprints.`);
  assert.match(newsHeadline({ ...ready, rows: [] }), /: nothing changed for your 3 ships and 12 blueprints\.$/);
  assert.match(newsHeadline(samples.patch_news_no_earlier), /first build of this channel/);
  assert.match(newsHeadline(samples.patch_news_not_read), /not read yet/);
  assert.equal(notComparedText([]), null);
  assert.equal(notComparedText(['recipe']), 'Not compared: recipes. One of the two builds did not have them read.');
  assert.equal(notComparedText(['price']), 'Shop prices are not compared: the app had UEX prices for only one of the two builds.');
  assert.equal(notComparedText(['recipe', 'price']), 'Not compared: recipes. One of the two builds did not have them read. Shop prices are not compared: the app had UEX prices for only one of the two builds.');
});

test('hidden until the next build, per channel', () => {
  const s = memory();
  assert.equal(patchNewsHidden(s, 'i', 'LIVE', '1.0'), false);
  assert.ok(hidePatchNews(s, 'i', 'live', '1.0'));
  assert.equal(patchNewsHidden(s, 'i', 'LIVE', '1.0'), true);
  assert.equal(patchNewsHidden(s, 'i', 'LIVE', '1.1'), false, 'a new build shows it again');
  assert.equal(patchNewsHidden(s, 'i', 'PTU', '1.0'), false, 'another channel');
  assert.equal(patchNewsHidden(s, 'i', 'LIVE', null), false);
  s.data.set(PATCH_NEWS_KEY, 'not json');
  assert.equal(patchNewsHidden(s, 'i', 'LIVE', '1.0'), false);
  assert.equal(hidePatchNews(null, 'i', 'LIVE', '1.0'), false);
  const full: HideStore = { getItem: () => null, setItem: () => { throw new Error('full'); } };
  assert.equal(hidePatchNews(full, 'i', 'LIVE', '1.0'), false);
});
