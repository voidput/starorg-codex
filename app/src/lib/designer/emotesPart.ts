/**
 * The `emotes` part, "All emotes" (docs/plans/specs/v2-panel-designer.md): every action of the
 * game's own emote category as keys, as many as fit, with Previous and Next where they do not all.
 * The list is the window's list of game actions (lib/stores/controls.svelte.ts): on a paired device
 * the device's own, where an emote the PC keeps to itself is shown and does not press. Pure; the
 * drawing is elements/EmotesElement.svelte, the tests tests/designeremotes.test.ts.
 */
import type { PadList } from '../actionsPad.ts';
import type { ActionsReady } from '../remote/actions.ts';
import { emoteWord } from '../telemetry.ts';
import { textWidth } from './fit.ts';
import { TOUCH_GAP_PX, TOUCH_MIN_PX } from './shapes.ts';

/** The game's category of emotes. */
export const EMOTES_CATEGORY = 'player_emotes';

export interface EmoteKey {
  action: string;
  /** Its name without "Emote:". */
  label: string;
}

const byLabel = (a: EmoteKey, b: EmoteKey) => a.label.localeCompare(b.label, 'en');

/** The emotes of a list, by name; null while there is no list. A device's PC-only names come without a category. */
export function emotesOf(list: Pick<PadList, 'actions' | 'pc_only'> | null): EmoteKey[] | null {
  if (!list) return null;
  const names = [...list.actions.filter((a) => a.category === EMOTES_CATEGORY).map((a) => a.action_name), ...list.pc_only.filter((a) => a.startsWith('emote_'))];
  return [...new Set(names)].map((action) => ({ action, label: emoteWord(action) })).sort(byLabel);
}

/** What the designer's previews draw where no list was read. */
export const SAMPLE_EMOTES: readonly EmoteKey[] =
  'agree angry atease attention blah bored bow burp cheer chicken clap come cry dance disagree failure flex flirt gasp gloat greet laugh launch point rude salute sit sleep smell taunt threaten wait wave whistle'
    .split(' ')
    .map((w) => ({ action: `emote_${w}`, label: emoteWord(`emote_${w}`) }))
    .sort(byLabel);

/** The one line drawn while there are no keys: what it waits for. */
export function emotesWait(o: { ready: ActionsReady; read: boolean; error: boolean }): string {
  if (!o.read) {
    if (o.ready === 'game_actions_off') return 'Waiting for "Allow game actions"';
    if (o.ready === 'device_off') return 'Waiting for the PC to allow actions from this device';
    if (o.ready === 'not_running') return 'Waiting for the game';
    return o.error ? "The game's emotes could not be read" : "Reading the game's emotes";
  }
  return 'The game lists its emotes once you have spawned';
}

/** Previous, Next and the "2 / 5" between them, on the line of the keys: their width. */
const COUNT_W = 44;
export const PAGER_W = 2 * TOUCH_MIN_PX + COUNT_W + 2 * TOUCH_GAP_PX;

export interface EmotesFit {
  cols: number;
  rows: number;
  /** Keys on one page. */
  per: number;
  pages: number;
  /** Where Previous and Next stand; null: every emote fits. */
  pager: 'under' | 'beside' | null;
}

const fits = (room: number, key: number) => Math.max(1, Math.floor((room + TOUCH_GAP_PX) / (key + TOUCH_GAP_PX)));

/** The least a key is wide: 44 px, or its longest word at 11 px. */
export function emoteKeyWidth(labels: readonly string[], wide = 1): number {
  const longest = Math.max(1, ...labels.flatMap((l) => l.split(' ').map((w) => w.length)));
  return Math.max(TOUCH_MIN_PX, Math.ceil(textWidth(longest, 11, true) * wide) + 14);
}

/** The keys and pages of `labels` in `w` by `h`: keys of 44 px at least, 8 px apart. */
export function emotesFit(labels: readonly string[], w: number, h: number, wide = 1): EmotesFit {
  const n = labels.length;
  const key = emoteKeyWidth(labels, wide);
  const cols = fits(w, key);
  const rows = fits(h, TOUCH_MIN_PX);
  if (cols * rows >= n) return { cols: Math.min(cols, Math.max(1, n)), rows: Math.max(1, Math.ceil(n / cols)), per: Math.max(1, n), pages: 1, pager: null };
  const under = { cols, rows: h >= 2 * TOUCH_MIN_PX + TOUCH_GAP_PX ? fits(h - TOUCH_MIN_PX - TOUCH_GAP_PX, TOUCH_MIN_PX) : 0 };
  const beside = { cols: w - PAGER_W - TOUCH_GAP_PX >= key ? fits(w - PAGER_W - TOUCH_GAP_PX, key) : 0, rows };
  const pager = beside.cols * beside.rows > under.cols * under.rows ? 'beside' : 'under';
  const g = pager === 'beside' ? beside : { cols, rows: Math.max(1, under.rows) };
  const per = g.cols * g.rows;
  return { ...g, per, pages: Math.ceil(n / per), pager };
}

/** A page that is there: the kept one, or the last where there are fewer now. */
export const emotesPage = (page: number, pages: number): number => Math.min(Math.max(0, page), Math.max(0, pages - 1));

/** The key an arrow key goes to from `at`; null: none (the key is not one of these, or there is no such place). */
export function emoteStep(at: number, n: number, cols: number, key: string): number | null {
  const to = key === 'ArrowRight' ? at + 1 : key === 'ArrowLeft' ? at - 1 : key === 'ArrowDown' ? at + cols : key === 'ArrowUp' ? at - cols : key === 'Home' ? 0 : key === 'End' ? n - 1 : -1;
  return to >= 0 && to < n && to !== at ? to : null;
}
