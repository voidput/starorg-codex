/**
 * Words and small rules for Settings backup (the plugin's page, the "Game settings" view of the
 * Backups screen, the restore dialog and the offer on Joysticks). Pure: no store, no DOM, so
 * node tests read it.
 */
import type { JoystickSlots } from './contract/joysticks';
import type { SettingsBackupMade, SettingsChange, SettingsComparison, SettingsCopy, SettingsCopyReason, SettingsFileLine, SettingsRestored } from './contract/settingsbackup';
import { fmtDateTime } from './format.ts';

/** The controls file in a copy, in any case. */
export const CONTROLS = 'user/client/0/profiles/default/actionmaps.xml';
export const isControls = (path: string): boolean => path.toLowerCase() === CONTROLS;

export const TEXT = {
  off: 'Copies of your game settings, keybinds and characters show here while it is on. Copies you already have are kept.',
  about: "Copies of the game's own files for your settings, keybinds, characters and power presets, kept in the app's folder on this PC. Never your launcher sign-in, recordings or captures.",
  empty: 'No copy yet. Start the game once so that it saves its settings, then press Back up now.',
  needsTelemetry: 'Copies at game start and game exit need Live telemetry, which tells the app that the game runs. Without it, copies are taken when the app starts and when you press Back up now.',
  folder: 'Copies your settings, keybinds and the names of your controllers into this folder; a synced folder takes them to that service.',
  noFolder: 'Pick a folder, or no second copy is made.',
  folderGone: 'This folder is not there now, or cannot be opened. Copies in the app are not affected.',
  whileWriting: 'Taken while the game wrote, so a file may be half old, half new',
  closeFirst: 'Close the game first: it saves its settings when it closes and would undo this.',
} as const;

export const REASON: Record<SettingsCopyReason, string> = {
  start: 'Game started',
  exit: 'Game closed',
  app: 'App started',
  manual: 'Back up now',
  before_restore: 'Before a restore',
};

/** The kinds of file, in the order they are listed. */
const KINDS: [string, (p: string) => boolean][] = [
  ['Keybinds (actionmaps.xml)', isControls],
  ['Game settings (attributes.xml)', (p) => p.endsWith('/attributes.xml')],
  ['Other profile files', (p) => p.includes('/profiles/')],
  ['Exported control mappings', (p) => p.includes('/controls/')],
  ['Characters', (p) => p.includes('/customcharacters/')],
  ['Ship power presets', (p) => p.includes('/powerpresets/')],
  ['Client settings (game.cfg)', (p) => p.endsWith('/game.cfg')],
  ['Console variables (USER.cfg)', (p) => p === 'user.cfg'],
  ['Menus and spawn screen', (p) => p.includes('/frontend/') || p.includes('/spawnscreen/')],
  ['Other files', () => true],
];

export const kindOf = (path: string): string => KINDS.find(([, is]) => is(path.toLowerCase()))![0];
export const fileName = (path: string): string => path.split('/').at(-1) ?? path;

/** The files by kind, each kind once, in the list's order. */
export function byKind<T>(items: readonly T[], path: (x: T) => string): { kind: string; items: T[] }[] {
  return KINDS.map(([kind]) => ({ kind, items: items.filter((x) => kindOf(path(x)) === kind) })).filter((g) => g.items.length);
}

/** "Keybinds (actionmaps.xml), Characters: 2 files" */
export function changedText(paths: readonly string[]): string {
  return byKind(paths, (p) => p)
    .map((g) => (g.items.length === 1 ? g.kind : `${g.kind}: ${g.items.length} files`))
    .join(', ');
}

const files = (n: number): string => (n === 1 ? '1 file' : `${n} files`);

/** What a row says besides its time and reason. */
export function copyNotes(c: SettingsCopy): string[] {
  const out: string[] = [];
  if (c.left_out) out.push(`Incomplete: ${files(c.left_out)} left out (too large, or held open by the game)`);
  if (c.while_writing) out.push(TEXT.whileWriting);
  // Taken before a restore into a channel that shares its user folder: it holds the others' files too.
  if (c.reason === 'before_restore' && Array.isArray(c.channels) && c.channels.length > 1) out.push(`Putting it back changes ${c.channels.join(' and ')}: they share one user folder`);
  return out;
}

export const CHANGE: Record<SettingsChange, string> = { same: 'Same as now', replaced: 'Will be replaced', added: 'Not there now' };

export function changeText(f: SettingsFileLine): string {
  return f.change === 'replaced' && f.now_time ? `Will be replaced; saved ${fmtDateTime(f.now_time)}` : CHANGE[f.change];
}

/** The chosen files a restore writes. */
export const writes = (c: SettingsComparison, chosen: ReadonlySet<string>): SettingsFileLine[] => c.files.filter((f) => chosen.has(f.path) && f.change !== 'same');

/** What the player loses, said before the button. Empty when no file in place is replaced. */
export function losses(c: SettingsComparison, chosen: ReadonlySet<string>): string[] {
  const gone = writes(c, chosen).filter((f) => f.change === 'replaced');
  if (!gone.length) return [];
  const since = fmtDateTime(c.copy.time);
  const out: string[] = [];
  if (gone.some((f) => isControls(f.path))) out.push(`Every keybind you changed since ${since}: the whole keybinds file (actionmaps.xml) goes back.`);
  if (gone.some((f) => f.path.toLowerCase() === 'user.cfg')) out.push(`Lines added to USER.cfg since ${since}, also the ones this app adds (your language, Live telemetry). The app offers them again.`);
  const rest = gone.filter((f) => !isControls(f.path) && f.path.toLowerCase() !== 'user.cfg');
  if (rest.length) out.push(`What changed since ${since} in: ${changedText(rest.map((f) => f.path))}.`);
  return out;
}

export function ackText(c: SettingsComparison, chosen: ReadonlySet<string>): string | null {
  const n = writes(c, chosen).filter((f) => f.change === 'replaced').length;
  return n ? `Replace ${files(n)} of the game on ${[c.into, ...c.also].join(' and ')}. What changed in ${n === 1 ? 'it' : 'them'} since this copy is lost.` : null;
}

/** Why the button cannot be used. */
export function notNow(c: SettingsComparison, chosen: ReadonlySet<string>): string | null {
  if (c.game_running) return TEXT.closeFirst;
  if (!chosen.size) return 'Choose at least one file.';
  if (!writes(c, chosen).length) return `Nothing to put back: ${c.into} has the same files already.`;
  return null;
}

export function restoredText(r: SettingsRestored): string {
  return `${files(r.written.length)} put back on ${r.into}.${r.before ? ' The files from before are kept as a copy.' : ''}${r.note ? ` ${r.note}` : ''}`;
}

export interface MadeText {
  tone: 'success' | 'info' | 'warning' | 'error';
  title: string;
  detail: string | null;
}

export function madeText(m: SettingsBackupMade): MadeText {
  if (m.failed) return { tone: 'error', title: 'Not every copy could be written', detail: 'Activity has the reason.' };
  const left = m.left_out ? `${files(m.left_out)} left out: too large, or held open by the game.` : null;
  if (m.folder_failed) return { tone: 'warning', title: m.made ? 'Copied in the app only' : 'Nothing new to copy', detail: 'Your folder for the second copy is missing or cannot be written.' };
  if (m.made) return { tone: left ? 'warning' : 'success', title: 'Your game settings are copied', detail: left };
  if (m.same) return { tone: 'info', title: 'Nothing changed since the newest copy', detail: 'Its time is moved to now.' };
  return { tone: 'warning', title: 'There is nothing to copy yet', detail: 'Start the game once so that it saves its settings.' };
}

/** The offer on Cockpit > Joysticks (the spec, 8a). */
export const JOYSTICKS = {
  title: 'Put your keybinds back from a copy',
  button: 'Look at this copy…',
  none: 'Settings backup has no copy from your saved order that is older than the last start of the game, so there is nothing to put back from here.',
  off: 'With Settings backup on, the app keeps copies of your keybinds and can put a good one back when this happens.',
} as const;

/** A restore is offered with the game closed only; while it runs the console lines are the way. */
export const offersCopy = (v: JoystickSlots): boolean => !v.game_running && (v.state === 'moved' || v.state === 'binds_moved' || v.state === 'duplicate');

/** What moved the sticks: put right first, or the next start does it again. */
export function joystickCause(v: JoystickSlots): string {
  switch (v.state) {
    case 'duplicate':
      return 'The cause: the computer reported a stick more than once (on Linux, Wine can do that after a replug). Put that right first, or the next start mixes the slots up again.';
    case 'moved':
      return 'The cause: the sticks came up in another order at the last start. Plug them in the way you always do before the next start, or they move again.';
    default:
      return 'The cause: the binds were moved to other slots, for example by a slot swap that the game saved. The sticks themselves are in their saved slots.';
  }
}

export const joystickCopyText = (takenAt: string): string => `The copy of ${fmtDateTime(takenAt)} has your saved order. It puts the whole keybinds file back, so binds you changed since then are lost. You see everything before anything is written.`;
