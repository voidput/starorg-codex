/**
 * Words for Devices > Joysticks (the plugin Joystick slots; components/screens/JoysticksScreen.svelte).
 * Rust compares (app/src-tauri/src/joysticks/order.rs); every sentence of the page is here.
 * Pure: no store, no DOM, so node tests read it.
 */
import type { JoystickBlock, JoystickFlightInput, JoystickGap, JoystickMove, JoystickSlotRow, JoystickSlots, JoystickStick } from './contract/joysticks';
import { fmtDateTime, type StatusTone } from './format.ts';

export const TEXT = {
  about: 'The game keeps your binds per joystick slot (js1, js2, and so on), not per stick. After a replug, a driver change or another start order, a stick can land in another slot, and its binds are then on the wrong stick.',
  reads: "Joystick slots only reads the game's files. It never changes your binds, and it never types or presses anything in the game.",
  save: 'Save the current order as good',
  saveAgain: 'Save the order again',
  replace: 'Replace the saved order?',
  saveWhen: 'Save it only when your binds feel right in the game.',
  cannotSave: 'The order can be saved once the app knows for sure which stick is where.',
  unreadable: 'The order you saved before cannot be read any more. Save it again when your binds feel right.',
  saves: 'The game saves this change.',
  after: 'Look here again afterwards. Save the order as good only when your binds feel right.',
  flight: 'What moves your ship, as the game last saved its controls. To change it, use Options, Keybindings in the game.',
  notOnStick: 'Not on a stick',
  flightNote: 'Keys, the mouse and a gamepad are not listed. Full input at 85% means the axis gives everything it has from 85% of its travel on.',
} as const;

export interface Headline {
  tone: StatusTone;
  title: string;
  /** What to do or know, one sentence group a line. */
  lines: string[];
}

const GAPS: Record<JoystickGap, string[]> = {
  no_controls_file: ['The game has no controls file (actionmaps.xml) for this channel yet. Start the game once, change a setting under Options and save it.'],
  controls_unreadable: ["The game's controls file (actionmaps.xml) cannot be read. Start the game and check your binds there. If they are gone, put your backup of the file back with the game closed."],
  controls_profiles: ["The game's controls file (actionmaps.xml) has several profiles and none is the default one, so the app cannot tell which one the game uses."],
  no_session: ['There is no Game.log for this channel, so the app does not know which stick the game put where. Start the game once with your sticks plugged in.'],
  no_sticks: ['Game.log names no stick for the last start. If the game is still starting, wait a moment and check again. If your sticks are not plugged in, plug them in and restart the game.'],
  log_older: ["The game's controls file was changed after the last session in Game.log, for example by a backup put back. Start the game once, then look here again."],
};

const names = (list: readonly string[]): string => (list.length < 2 ? (list[0] ?? '') : `${list.slice(0, -1).join(', ')} and ${list.at(-1)}`);

export function headline(v: JoystickSlots): Headline {
  switch (v.state) {
    case 'not_enough_data':
      return { tone: 'muted', title: 'Not enough data to compare', lines: v.gap ? GAPS[v.gap] : [] };
    case 'no_saved_order':
      return { tone: 'info', title: 'No saved order yet', lines: ['If your binds feel right in the game now, save this order as good. From then on this page tells you when a stick has moved.'] };
    case 'matches':
      return { tone: 'success', title: 'Your sticks are where you saved them', lines: strays(v) ? [`${strays(v)}. If your sticks work as they should, those are probably left over from an earlier session.`] : ['Nothing to do.'] };
    case 'binds_moved':
      return {
        tone: 'warning',
        title: 'Your sticks are where you saved them, but their binds are not',
        lines: ['Binds are on other slots than when you saved. A slot swap from another session leaves that behind.', 'If you have a backup of actionmaps.xml, put it back with the game closed. If your binds feel right as they are, save the order again.'],
      };
    case 'moved':
      return { tone: 'warning', title: 'Your sticks are in other slots than you saved', lines: v.commands.length ? [`Their binds are still on the old slots. ${v.commands.length === 1 ? 'This console line puts' : 'These console lines put'} them back on the right sticks.`] : ['The app does not offer the console lines now:'] };
    case 'followed':
      return { tone: 'info', title: 'Your sticks are in other slots, and their binds are there with them', lines: ['Nothing to swap. If your binds feel right in the game, save this order as good.'] };
    case 'missing':
      return {
        tone: 'warning',
        title: `${v.missing.length === 1 ? 'A saved stick is' : 'Saved sticks are'} missing: ${names(v.missing.map((m) => m.stick.name))}`,
        lines: ['Quit the game, plug it in, restart the launcher and start the game again.', 'Do not swap slots until then: the game saves a swap, and the order would be wrong once the stick is back.'],
      };
    case 'duplicate':
      return {
        tone: 'warning',
        title: `${names(twice(v))} ${twice(v).length === 1 ? 'is' : 'are'} there more than once`,
        lines: ['The computer reported the same stick again, for example after a replug or a driver change. Quit the game, restart the launcher and start the game again. If that does not help, restart the PC.', 'Do not swap slots and do not change binds until then: the game saves both.'],
      };
    case 'new_stick':
      return {
        tone: 'warning',
        title: `Not in your saved order: ${names(v.rows.filter((r) => r.state === 'new').map((r) => r.now?.name ?? ''))}`,
        lines: ['If you do not need it, quit the game, unplug it, restart the launcher and start the game again.', 'If it stays, check your binds in the game and save the order again when they feel right.'],
      };
  }
}

/** "js7 has 12 binds and no stick" */
const strays = (v: JoystickSlots): string => names(v.rows.filter((r) => r.state === 'binds_only').map((r) => `js${r.slot} has ${bindsText(r.binds)} and no stick`));
const twice = (v: JoystickSlots): string[] => [...new Set(v.rows.filter((r) => r.state === 'duplicate').map((r) => r.now?.name ?? ''))];

const BLOCKS: Record<JoystickBlock, string> = {
  twins: 'Two of your sticks have the same name and product id, so the app cannot tell which one is which.',
  game_not_running: 'The game is closed, and each start can put the sticks in other slots. Start the game with your sticks plugged in, then look here again.',
  controls_older: 'The game has not saved its controls since this start, so its file may be out of date. In the game, change a setting under Options and save it, then look here again.',
  sources_disagree: "Game.log and the game's controls file name different sticks for a slot, so one of them is out of date.",
  too_few_binds: 'The sticks that moved had too few binds when you saved to find them again. Check them in the game under Options, Keybindings.',
  binds_unclear: 'Your binds changed a lot since you saved the order, so the app cannot tell which slot they belong to now. Check them in the game. If they feel right, save the order again.',
};

/** Why there are no console lines, each with what to do; the simple way first. */
export function blockLines(v: JoystickSlots): string[] {
  if (v.state !== 'moved' || !v.blocks.length) return [];
  // The game's closed file is old by itself: starting the game comes first.
  const said = v.blocks.includes('game_not_running') ? v.blocks.filter((b) => b !== 'controls_older') : v.blocks;
  return said.map((b) => BLOCKS[b]);
}

/** Before any swap: often the old order comes back by itself. */
export const SIMPLE_WAY = 'Often this is enough: quit the game, plug the sticks in the way you always do, restart the launcher and start the game again.';

/** Where the console lines go and what they do. */
export function howTo(lines: number): string {
  const open = 'In the game, open the console with the key above Tab (~ or `).';
  return lines === 1
    ? `${open} Type the line once and press Enter. It makes the binds of the two slots trade places. The sticks keep their slots.`
    : `${open} Type each line once, from top to bottom, and press Enter after each. The order matters. Each line makes the binds of two slots trade places. The sticks keep their slots.`;
}

export interface RowWords {
  tone: StatusTone;
  label: string;
}

export function rowState(r: JoystickSlotRow): RowWords {
  switch (r.state) {
    case 'unchecked':
      return { tone: 'muted', label: 'Not compared' };
    case 'same':
      return { tone: 'success', label: 'In its saved slot' };
    case 'moved':
      return { tone: 'warning', label: r.was ? `Moved from js${r.was}` : 'Moved' };
    case 'new':
      return { tone: 'warning', label: 'Not in the saved order' };
    case 'duplicate':
      return { tone: 'warning', label: 'There more than once' };
    case 'twin':
      return { tone: 'warning', label: 'Same as another stick' };
    case 'missing':
      return { tone: 'warning', label: 'Missing' };
    case 'empty':
      return { tone: 'muted', label: 'No stick here now' };
    case 'binds_only':
      return { tone: 'warning', label: 'Binds, but no stick' };
  }
}

export const bindsText = (n: number | null): string => (n === null ? 'Unknown' : n === 1 ? '1 bind' : `${n} binds`);

/** The stick's name; with the start of its product id when another one has the same name. */
export function stickName(s: JoystickStick, all: readonly JoystickSlotRow[]): string {
  const other = all.some((r) => [r.now, r.saved].some((x) => x && x.name === s.name && x.guid !== s.guid));
  return other && s.guid ? `${s.name} (${s.guid.slice(0, 8)})` : s.name || s.guid;
}

const MOVES: Record<JoystickMove, { label: string; low: string; high: string }> = {
  pitch: { label: 'Pitch', low: 'nose down', high: 'nose up' },
  yaw: { label: 'Yaw', low: 'left', high: 'right' },
  roll: { label: 'Roll', low: 'left', high: 'right' },
  strafe_lateral: { label: 'Strafe left and right', low: 'left', high: 'right' },
  strafe_vertical: { label: 'Strafe up and down', low: 'down', high: 'up' },
  throttle: { label: 'Throttle, forward and back', low: 'back', high: 'forward' },
};

const AXIS: Record<string, string> = { x: 'X axis', y: 'Y axis', z: 'Z axis', rotx: 'X rotation', roty: 'Y rotation', rotz: 'Z rotation', slider1: 'Slider 1', slider2: 'Slider 2' };

/** The game's name of a control in words; one the app does not know stays as the game writes it. */
export function controlName(input: string): string {
  const one = (part: string): string => {
    const button = /^button(\d+)$/.exec(part);
    if (button) return `Button ${button[1]}`;
    const hat = /^hat(\d+)_(up|down|left|right)$/.exec(part);
    if (hat) return `Hat ${hat[1]} ${hat[2]}`;
    return Object.hasOwn(AXIS, part) ? AXIS[part]! : part;
  };
  return input.split('+').map(one).join(' + ');
}

const isAxis = (input: string): boolean => Object.hasOwn(AXIS, input.split('+').at(-1) ?? '');

/** One line of the flight table. */
export interface FlightLine {
  slot: string;
  control: string;
  /** Empty for a button or a hat: the page does not know it for those. */
  inverted: '' | 'Yes' | 'No';
  full: string;
  from: 'Game default' | 'Set by you';
}

/** The flight table: a move with its lines; no line: nothing on a stick. The two ways of a move on one slot share a line. */
export function flightRows(v: JoystickSlots): { move: JoystickMove; label: string; lines: FlightLine[] }[] {
  if (!Array.isArray(v.flight)) return [];
  return v.flight.map(({ move, inputs }) => {
    const words = MOVES[move];
    const lines: FlightLine[] = [];
    const pairs = new Map<string, FlightLine>();
    for (const i of inputs) {
      const from = i.game_default ? 'Game default' : 'Set by you';
      const control = i.way ? `${controlName(i.input)} (${words[i.way]})` : controlName(i.input);
      const pair = i.way && !isAxis(i.input) ? `${i.slot} ${from}` : null;
      const before = pair === null ? undefined : pairs.get(pair);
      if (before) {
        before.control += `, ${control}`;
        continue;
      }
      const axis = isAxis(i.input);
      const line: FlightLine = { slot: `js${i.slot}`, control, inverted: axis ? yesNo(i) : '', full: i.saturation === null ? '' : `${i.saturation}%`, from };
      if (pair !== null) pairs.set(pair, line);
      lines.push(line);
    }
    return { move, label: words.label, lines };
  });
}

const yesNo = (i: JoystickFlightInput): 'Yes' | 'No' => (i.inverted ? 'Yes' : 'No');

/** What the answer rests on: what a file says, and what the app cannot see. */
export function sources(v: JoystickSlots): { known: string[]; guessed: string[] } {
  const known: string[] = [];
  if (v.session_at) known.push(`Game.log: the sticks the game found at its last start, ${fmtDateTime(v.session_at)}.`);
  if (v.controls_at && v.rows.some((r) => r.binds !== null)) known.push(`The game's controls file (actionmaps.xml): the binds per slot, as the game saved them ${fmtDateTime(v.controls_at)}.`);
  if (v.saved_at) known.push(`Your good order, saved ${fmtDateTime(v.saved_at)}.`);
  known.push(v.game_running ? 'The game is running.' : 'The game is closed.');
  const guessed: string[] = [];
  if (v.session_at) {
    guessed.push('A stick plugged in or out while the game runs is not in Game.log.');
    if (!v.game_running) guessed.push('The next start can give the sticks other slots.');
  }
  const ids = v.rows.flatMap((r) => (r.now ? [`${r.now.name} ${r.now.guid}`] : []));
  if (v.state !== 'duplicate' && new Set(ids).size < ids.length) guessed.push('Two sticks have the same name and product id. The app cannot tell when they trade places.');
  if (v.agree === false) guessed.push('The two files name different sticks. The table shows the ones from Game.log.');
  if (v.agree === null && v.rows.some((r) => r.now)) guessed.push(`The table shows only what ${v.session_at && v.gap !== 'no_sticks' ? 'Game.log' : "the game's controls file"} says.`);
  return { known, guessed };
}

/** How the save button acts: shown but off, one click, or a second click to replace. */
export function saveAction(v: JoystickSlots): { can: boolean; ask: boolean; label: string } {
  const replaces = v.saved_at !== null;
  return { can: v.can_save, ask: replaces && v.state !== 'matches' && v.state !== 'followed', label: v.state === 'matches' ? TEXT.saveAgain : TEXT.save };
}

/** After the game shows as running, one more read: it names its sticks a few seconds into its start. */
export const SETTLE_MS = 20_000;
