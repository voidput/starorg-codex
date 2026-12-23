/**
 * The small link diagram under a standby (LinkDiagram.svelte): two nodes, the PC app and the
 * game, and the line between them, drawn by the actual reason there is no live data, on the
 * display window's and LAN view's cockpit standby, the paired page's "Connecting to your PC"
 * and its reconnect banner. Decorative (`aria-hidden`): the sentence next to it says it in
 * words. Quiet, as the touch-display widgets' waiting screen draws it: a dot per end, filled
 * when that end is there, a 2 px line. Pure; tests: tests/linkdiagram.test.ts.
 *
 * Every reason (the page phase, lib/telemetry.ts `pagePhase`; the paired page's own states and
 * the PC's `lan_note`, lib/remote/view.ts `LAN_NOTES`) maps to one drawing or to none:
 *
 * | reason            | where, what it says                                   | PC app | game   | line   |
 * |-------------------|-------------------------------------------------------|--------|--------|--------|
 * | pc_connecting     | paired page: "Connecting to your PC…"                 | hollow | hollow | dashed |
 * | pc_lost           | paired page: "Lost the connection… Trying again"      | hollow | hollow | broken |
 * | removed           | paired page: "Removed on the PC" (keeps its own screen) | none   |        |        |
 * | starting          | "Reading the game's schema"                           | filled | hollow | dashed |
 * | connecting        | "Looking for the game"                                | filled | hollow | dashed |
 * | waiting           | "Waiting for the game"                                | filled | hollow | dashed |
 * | waiting_no_line   | "One line is missing in USER.cfg": no stream will come  | filled | hollow | broken |
 * | stopped           | display window: "Stopped", Start offered              | filled | hollow | broken |
 * | stopped_device    | paired page: stopped, the PC starts it by itself       | filled | hollow | dashed |
 * | note_no_line      | paired page: the game is not set up on the PC          | filled | hollow | broken |
 * | note_start_failed | paired page: the PC could not start reading             | filled | hollow | broken |
 * | unreachable       | "Cannot reach the game"                               | filled | hollow | broken |
 * | refused           | "The game refused the passphrase" (the game answered) | filled | filled | broken |
 * | no_passphrase     | "The game has no passphrase yet" (it answered)        | filled | filled | broken |
 * | no_schema         | "Cannot read this build"                              | filled | hollow | broken |
 * | no_frames         | "Connected": frames start once you have spawned       | filled | filled | solid  |
 * | replay_loading    | a recording loads: not about the link                 | none   |        |        |
 * | on_foot, in_ship  | live data: no standby                                 | none   |        |        |
 *
 * Dashed: being made, or will be by itself; broken: not there and not coming by itself; solid:
 * up. The PC app's dot is hollow only where the page cannot reach the PC (a paired device).
 */
import type { PagePhase } from './telemetry.ts';

export type LinkReason =
  | 'pc_connecting'
  | 'pc_lost'
  | 'removed'
  | 'starting'
  | 'connecting'
  | 'waiting'
  | 'waiting_no_line'
  | 'stopped'
  | 'stopped_device'
  | 'note_no_line'
  | 'note_start_failed'
  | 'unreachable'
  | 'refused'
  | 'no_passphrase'
  | 'no_schema'
  | 'no_frames'
  | 'replay_loading'
  | 'on_foot'
  | 'in_ship';

/** One drawing: each end filled (there) or hollow, and the line. */
export interface LinkDiagramView {
  app: 'filled' | 'hollow';
  game: 'filled' | 'hollow';
  line: 'solid' | 'dashed' | 'broken';
}

const d = (app: LinkDiagramView['app'], game: LinkDiagramView['game'], line: LinkDiagramView['line']): LinkDiagramView => ({ app, game, line });

/** The table above, as code (a test checks every reason is in it). */
export const LINK_DIAGRAM: Readonly<Record<LinkReason, LinkDiagramView | null>> = {
  pc_connecting: d('hollow', 'hollow', 'dashed'),
  pc_lost: d('hollow', 'hollow', 'broken'),
  removed: null,
  starting: d('filled', 'hollow', 'dashed'),
  connecting: d('filled', 'hollow', 'dashed'),
  waiting: d('filled', 'hollow', 'dashed'),
  waiting_no_line: d('filled', 'hollow', 'broken'),
  stopped: d('filled', 'hollow', 'broken'),
  stopped_device: d('filled', 'hollow', 'dashed'),
  note_no_line: d('filled', 'hollow', 'broken'),
  note_start_failed: d('filled', 'hollow', 'broken'),
  unreachable: d('filled', 'hollow', 'broken'),
  refused: d('filled', 'filled', 'broken'),
  no_passphrase: d('filled', 'filled', 'broken'),
  no_schema: d('filled', 'hollow', 'broken'),
  no_frames: d('filled', 'filled', 'solid'),
  replay_loading: null,
  on_foot: null,
  in_ship: null,
};

/**
 * The PC's `lan_note` values this page draws (the keys of lib/remote/view.ts `LAN_NOTES`, which
 * a test keeps in step), or any other string: a newer PC may send one this page does not know,
 * drawn as no note. (`string & {}` keeps the known ones offered without swallowing them.)
 */
export type LanNoteKey = 'no_line' | 'start_failed' | (string & {});

/**
 * The reason for a standby: the paired page's own states first (removed, lost, not connected
 * yet), then the page phase; a paired device's "stopped" by the PC's `lan_note` (none, or one
 * this page does not know: the PC starts it by itself); "waiting" with the channel's USER.cfg
 * telemetry line missing (`lineMissing`, as the hero says it) is broken: no stream will come.
 */
export function linkReason(s: { phase: PagePhase | null; device?: boolean; ready?: boolean; lost?: boolean; removed?: boolean; note?: LanNoteKey | null; lineMissing?: boolean }): LinkReason | null {
  if (s.removed) return 'removed';
  if (s.lost) return 'pc_lost';
  if (s.device && s.ready === false) return 'pc_connecting';
  if (!s.phase) return null;
  if (s.phase === 'stopped' && s.device) return s.note === 'no_line' ? 'note_no_line' : s.note === 'start_failed' ? 'note_start_failed' : 'stopped_device';
  if (s.phase === 'waiting' && s.lineMissing) return 'waiting_no_line';
  return s.phase;
}

/** The drawing for a standby, or null for none. */
export function linkDiagram(s: Parameters<typeof linkReason>[0]): LinkDiagramView | null {
  const r = linkReason(s);
  return r ? LINK_DIAGRAM[r] : null;
}
