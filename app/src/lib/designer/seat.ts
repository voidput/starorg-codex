/**
 * A panel's seat (docs/plans/specs/v2-panel-designer.md 3.1, `needs.seat`): which seat the player
 * sits in, whether a panel's needs are met, the words it says otherwise, and the editor's changes.
 *
 * - The seat comes from `game.mode` (crates/starorg-telemetry/src/context.rs): `pilot`, `gunner`
 *   (a turret, a mining or salvage turret too) or `crew` (any other seat: a passenger, a crew
 *   station); `onfoot` and `eva` are in no seat. Any other reading (none yet, loading, the menu, a
 *   replay without it) is not known: the panel shows, as with no Follow context.
 * - `outsideOf`: `context` first (the activity, as before), then the seat. No context (the editor,
 *   previews, pictures, overlays, a replay): never outside.
 * - Words: the panel's own `empty`, else for a seat need "Pilot seat only" and the like, else
 *   "Not now".
 *
 * Pure; node tests (tests/seat.test.ts).
 */
import type { FollowPage } from '../followPage.ts';
import type { TelemetrySignals } from '../contract/telemetry.ts';
import { CONTEXTS, SEATS, type Panel, type Seat } from './panel.ts';
import { readSignal } from './values.ts';

export type Needs = NonNullable<Panel['needs']>;

/** The player's seat now; `none` on foot or in EVA; null while not known. */
export type SeatNow = Seat | 'none' | null;

/** The activities in which there is a seat: ticking a seat with none ticked ticks these. */
export const SEATED: readonly FollowPage[] = ['ship', 'ground', 'quantum', 'mining', 'salvage'];

export const SEAT_WORDS: Readonly<Record<Seat, string>> = { pilot: 'Pilot', gunner: 'Gunner', crew: 'Crew' };

/** The seat `game.mode` says, from a `telemetry_signals` answer. */
export function seatNow(values: TelemetrySignals | null | undefined): SeatNow {
  const r = readSignal(values ?? null, 'game.mode');
  if (r.t !== 'state') return null;
  if ((SEATS as readonly string[]).includes(r.key)) return r.key as Seat;
  return r.key === 'onfoot' || r.key === 'eva' ? 'none' : null;
}

/** Why the panel is not drawn now: its activity, its seat, or null (drawn). */
export function outsideOf(needs: Panel['needs'], context: FollowPage | null, seat: SeatNow): 'context' | 'seat' | null {
  if (!needs || context === null) return null;
  if (!needs.context.includes(context)) return 'context';
  if (needs.seat?.length && seat !== null && (seat === 'none' || !needs.seat.includes(seat))) return 'seat';
  return null;
}

/** "Pilot seat only", "Pilot or gunner seat only"; every seat: "In a seat only". */
export function seatWords(seat: readonly Seat[]): string {
  const s = SEATS.filter((x) => seat.includes(x));
  if (!s.length || s.length === SEATS.length) return 'In a seat only';
  return `${[SEAT_WORDS[s[0]!], ...s.slice(1).map((x) => SEAT_WORDS[x].toLowerCase())].join(s.length === 2 ? ' or ' : ', ')} seat only`;
}

/** The line a panel says instead of its elements. */
export function outsideWords(needs: Panel['needs']): string {
  return needs?.empty ?? (needs?.seat?.length ? seatWords(needs.seat) : 'Not now');
}

// ---- The editor's changes: each keeps the other fields ----------------------------------------------

const made = (context: readonly FollowPage[], seat: readonly Seat[] | undefined, empty: string | undefined): Panel['needs'] =>
  context.length ? { context: CONTEXTS.filter((c) => context.includes(c)), ...(seat?.length ? { seat: SEATS.filter((x) => seat.includes(x)) } : {}), ...(empty ? { empty } : {}) } : undefined;

/** An activity ticked or not. None left: no need at all, the seats go too. */
export function withContext(needs: Panel['needs'], c: FollowPage, on: boolean): Panel['needs'] {
  const now = needs?.context ?? [];
  return made(on ? [...now, c] : now.filter((x) => x !== c), needs?.seat, needs?.empty);
}

/** A seat ticked or not. With no activity ticked yet, ticking one ticks the activities with a seat. */
export function withSeat(needs: Panel['needs'], s: Seat, on: boolean): Panel['needs'] {
  const now = needs?.seat ?? [];
  const seat = on ? [...now, s] : now.filter((x) => x !== s);
  if (!needs) return on ? made(SEATED, seat, undefined) : undefined;
  return made(needs.context, seat, needs.empty);
}

/** The words said otherwise; empty: the default words. */
export function withEmpty(needs: Needs, empty: string): Panel['needs'] {
  return made(needs.context, needs.seat, empty || undefined);
}
