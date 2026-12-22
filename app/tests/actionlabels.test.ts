// Every action the Actions page, the Actions tab and the quick bar can show has a readable name:
// never a raw identifier (camelCase, underscores), for the game's full list (PTU 5.0.205), the
// sample data and the action-state map (lib/telemetry.ts `humanName`, `emoteWord`).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { emoteWord, humanName } from '../src/lib/telemetry.ts';
import { FULL_ACTIONS, fullActionList } from '../src/lib/contract/mock-actions.ts';

const RAW = /[a-z][A-Z]|_/;
const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const map = JSON.parse(readFileSync(new URL('../../crates/starorg-telemetry/data/action_state_map.json', import.meta.url), 'utf8'));

function mapActions(): string[] {
  const out = new Set<string>();
  for (const g of map.groups ?? []) for (const a of Object.keys(g.actions ?? {})) out.add(a);
  for (const a of map.stateless ?? []) if (!a.includes('*')) out.add(a);
  return [...out];
}

test('the full list: 191 actions in 17 categories', () => {
  assert.equal(fullActionList().length, 191);
  assert.equal(Object.keys(FULL_ACTIONS).length, 17);
});

test('no shown name is a raw identifier: actions and categories of every list', () => {
  const names = new Set<string>([...fullActionList().map((a) => a.action_name), ...samples.telemetry_actions.actions.map((a: { action_name: string }) => a.action_name), ...mapActions()]);
  const cats = new Set<string>([...Object.keys(FULL_ACTIONS), ...samples.telemetry_actions.actions.map((a: { category: string }) => a.category)]);
  const bad = [...names, ...cats].map((n) => [n, humanName(n)]).filter(([, h]) => RAW.test(h!) || !h);
  assert.deepEqual(bad, []);
  for (const e of FULL_ACTIONS.player_emotes!) {
    const w = emoteWord(e);
    assert.ok(!RAW.test(w) && !/^emote/i.test(w), `${e}: ${w}`);
  }
});

test('the names players see', () => {
  assert.equal(humanName('toggleEquipHelmet'), 'Helmet on / off');
  assert.equal(humanName('pc_pit_inventory'), 'Inventory');
  assert.equal(humanName('mobiglas'), 'Mobiglas');
  assert.equal(humanName('emote_atease'), 'Emote: At ease');
  assert.equal(emoteWord('emote_atease'), 'At ease');
  assert.equal(emoteWord('emote_agree'), 'Agree');
  assert.equal(humanName('player_emotes'), 'Emotes');
  assert.equal(humanName('v_ifcs_speed_limiter_up'), 'Speed limit up');
  assert.equal(humanName('v_mining_use_consumable1'), 'Mining consumable 1');
  assert.equal(humanName('v_inc_scan_focus_level'), 'Scan focus +');
  assert.equal(humanName('v_dec_scan_focus_level'), 'Scan focus -');
  assert.equal(humanName('v_weapon_pip_prec_line_toggle'), 'Precision lines on / off');
  assert.equal(humanName('v_ifcs_proximity_assist_toggle'), 'Prox assist');
  assert.equal(humanName('v_power_set_off'), 'Power off');
  // The fallback spells the game's abbreviations out.
  assert.equal(humanName('v_inc_something_new'), 'Increase something new');
  assert.equal(humanName('someNewAction_here'), 'Some new action here');
});

/** Identifier shapes a shown name must not keep: "... toggle", "Power set ...", abbreviations. */
const SHAPED = /( toggle$|^toggle |^power set |^power toggle|\b(inc|dec|prec|qdrive|gforce|gmeter|doorlocks|portlocks|consumable\d)\b|^ifcs (proximity|vector|gravity|speed|stability|wind|command|core)|^weapon |^flight advanced|^master mode|^scanning trigger)/i;

test('no shown name keeps an identifier shape (toggle, set, abbreviations), for the full list and the map', () => {
  const names = new Set<string>([...fullActionList().map((a) => a.action_name), ...mapActions()]);
  const bad = [...names].filter((n) => !/^emote_/.test(n)).map((n) => [n, humanName(n)]).filter(([, h]) => SHAPED.test(h!));
  assert.deepEqual(bad, []);
});

test('no two actions of one category share a shown name (the on, off and toggle of a group stay apart)', () => {
  for (const [cat, list] of Object.entries(FULL_ACTIONS)) {
    const seen = new Map<string, string>();
    for (const a of list) {
      const h = humanName(a);
      assert.ok(!seen.has(h), `${cat}: ${a} and ${seen.get(h)} both read "${h}"`);
      seen.set(h, a);
    }
  }
});

test('an unverified group: its buttons read their own action, all different, and claim no state', async () => {
  const { buttonView } = await import('../src/lib/cockpit/press.ts');
  const groups: Record<string, string[]> = {};
  for (const g of map.groups ?? []) groups[g.id] = Object.keys(g.actions ?? {});
  for (const [gid, actions] of Object.entries(groups)) {
    if (actions.length < 2) continue;
    const labels = actions.map((a) => {
      const control = { action_name: a, group: gid, text: 'ON', on: true, lit: true, caution: false, available: true, reason: null, verified: false, tone: 'lit' as const };
      const v = buttonView({ action: a, control, group: undefined, parked: false, kind: 'local', ready: 'ready', listed: true, dangerous: false, pending: undefined, word: undefined } as never);
      assert.equal(v.state, null, `${a}: no state word`);
      assert.equal(v.lit, false, `${a}: not lit`);
      assert.equal(v.tone, 'muted', `${a}: no tone`);
      assert.ok(!RAW.test(v.label), `${a}: ${v.label}`);
      return v.label;
    });
    assert.equal(new Set(labels).size, labels.length, `${gid}: ${labels.join(', ')}`);
  }
});
