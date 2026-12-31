/** When an assistant's new round takes the place of the one shown (lib/designer/followRule.ts). */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { FollowRule, RELEASE_MS, SETTLE_MS, SWAP_GAP_MS } from '../src/lib/designer/followRule.ts';

function rule() {
  const clock = { t: 10_000 };
  const r = new FollowRule<string>('one', () => clock.t);
  return { r, clock, pass: (ms: number) => (clock.t += ms) };
}

test('going back takes the place only of a round the player has seen, or one said to be unreadable', () => {
  const { r, pass } = rule();
  assert.equal(r.mayGoBack(), null);
  // A round between the pointer going down and up, and one that waits already.
  r.hold('look', true);
  r.press();
  r.arrive('two');
  r.release();
  assert.equal(r.mayGoBack(), 'newer');
  pass(60_000);
  assert.equal(r.mayGoBack(), 'newer', 'until it was looked at');
  r.showNow();
  assert.equal(r.mayGoBack(), 'settling');
  pass(SETTLE_MS);
  assert.equal(r.mayGoBack(), null);
  // One that cannot be read never becomes the newest: going back is the way out, once that is said.
  r.press();
  r.unreadable(3);
  pass(60);
  r.release();
  assert.equal(r.mayGoBack(), 'changed', 'it came under the click');
  pass(SETTLE_MS - 61);
  r.press();
  assert.equal(r.mayGoBack(), 'changed', 'only just said');
  pass(1);
  assert.equal(r.mayGoBack(), null);
  r.release();
  assert.equal(r.mayAct(), null, 'Save has its own reason to be off');
  r.unreadable(4);
  assert.equal(r.mayGoBack(), 'changed', 'and another one after it');
});

test('with nothing in its way a new round comes in at once', () => {
  const { r } = rule();
  assert.equal(r.due(), null, 'nothing new');
  r.arrive('two');
  assert.equal(r.due(), 0);
  assert.ok(r.step());
  assert.equal(r.shown, 'two');
});

test('every hold keeps the drawing, and the swap comes 400 ms after the last one ended', () => {
  assert.equal(RELEASE_MS, 400);
  for (const name of ['pointer', 'bar', 'dialog', 'box', 'busy', 'looking']) {
    const { r, pass } = rule();
    r.hold(name, true);
    r.hold('other', true);
    r.arrive('two');
    pass(60_000);
    assert.equal(r.due(), null, name);
    r.hold(name, false);
    assert.equal(r.step(), false, 'the other one still holds');
    r.hold('other', false);
    assert.equal(r.due(), 400);
    pass(399);
    assert.equal(r.step(), false);
    assert.equal(r.shown, 'one');
    pass(1);
    assert.ok(r.step());
  }
});

test('ending a hold that was not there changes nothing', () => {
  const { r } = rule();
  r.arrive('two');
  r.hold('pointer', false);
  assert.equal(r.due(), 0);
});

test('fast rounds: one swap a second, and those in between are skipped', () => {
  assert.equal(SWAP_GAP_MS, 1000);
  const { r, pass } = rule();
  const seen: string[] = [];
  for (let i = 0; i < 50; i++) {
    r.arrive(`round ${i}`);
    if (r.step()) seen.push(r.shown);
    pass(100);
  }
  assert.deepEqual(seen, ['round 0', 'round 10', 'round 20', 'round 30', 'round 40']);
  r.step();
  assert.equal(r.shown, 'round 49', 'the last one is not lost');
});

test('nothing acts for 800 ms after a swap is painted', () => {
  assert.equal(SETTLE_MS, 800);
  const { r, pass } = rule();
  assert.equal(r.mayAct(), null, 'nothing was swapped yet');
  r.arrive('two');
  r.step();
  pass(50);
  r.painted();
  pass(799);
  assert.equal(r.mayAct(), 'settling');
  assert.equal(r.mayPick(), 'settling');
  pass(1);
  assert.equal(r.mayAct(), null);
});

test('a press before a swap does not count after it', () => {
  const { r, pass } = rule();
  r.press();
  r.arrive('two');
  // Whatever let it through (the player pressed "Show it now" with the keyboard): still not this click.
  r.showNow();
  pass(SETTLE_MS);
  assert.equal(r.mayAct(), 'changed');
  r.release();
  assert.equal(r.mayAct(), 'changed');
  pass(600);
  assert.equal(r.mayAct(), null, 'long over: a click with no press before it (a screen reader) counts');
  r.press();
  r.release();
  assert.equal(r.mayAct(), null);
});

test('a round that waits stops Save, but not a comment on what is shown', () => {
  const { r } = rule();
  r.hold('bar', true);
  r.arrive('two');
  r.press();
  assert.equal(r.mayAct(), 'newer');
  assert.equal(r.mayPick(), null);
});

test('with following off nothing comes in but by the click', () => {
  const { r, pass } = rule();
  r.following = false;
  r.arrive('two');
  pass(60_000);
  assert.equal(r.due(), null);
  assert.equal(r.step(), false);
  assert.equal(r.mayAct(), 'newer');
  r.showNow();
  assert.equal(r.shown, 'two');
});
