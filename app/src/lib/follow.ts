/**
 * "Follow what I'm doing" (docs/plans/specs/telemetry-display-window.md#follow-what-im-doing):
 * the telemetry display window and the Live telemetry page switch to the page that fits what
 * the player does in game ([`followPage`]), off by default, one switch stored with the display's
 * settings (localStorage, both windows). Pure; the runes side is lib/stores/follow.svelte.ts.
 *
 * Never mid-interaction: a switch waits until the page has not been touched (a press, a key, a
 * wheel) for `FOLLOW_IDLE_MS`. It acts once per context: a context already acted on, or the one
 * that held when you picked a page yourself, is "handled", so a manual pick pauses following
 * until the context changes again. A page just opened counts as picked: its first context is
 * taken as it is (the page opens where you left it); turning the switch on follows at once. No
 * context (menu, loading, offline, a replay) leaves the page.
 */
import type { DisplayPage } from './display.ts';
import type { FollowPage } from './followPage.ts';
import type { TelemetryTab } from './telemetry.ts';

/** The switch, in localStorage ('1' on; anything else off). Shared by both windows. */
export const DISPLAY_FOLLOW_KEY = 'starorg.telemetry.display.follow';
/** How long the page must be left alone before following switches it. */
export const FOLLOW_IDLE_MS = 10_000;

/** A saved switch: on only when it says so (off by default). */
export const parseFollow = (v: string | null | undefined): boolean => v === '1';

/**
 * The display window's page for each context. It has three pages (Cockpit, Missions, Session),
 * and the Cockpit is the one for whatever you do in game: its body is the vitals on foot, the
 * flight and ship in a seat (a ground vehicle too), the quantum strip while traveling. No page
 * of its own for mining or salvage, so those are the ship's.
 */
export const DISPLAY_FOLLOW: Record<FollowPage, DisplayPage> = { foot: 'cockpit', ship: 'cockpit', ground: 'cockpit', quantum: 'cockpit', mining: 'cockpit', salvage: 'cockpit' };

/**
 * Whether following may switch the display window's page now: never while its Actions page is
 * shown (buttons being pressed stay put); it looks again once that page is left, and takes the
 * context then as it is (`useFollow`'s `active`: shown again counts as just opened).
 */
export const followActive = (page: DisplayPage): boolean => page !== 'actions';

/**
 * The Live telemetry page's tab for each context: Now (the Cockpit at the top, brought back into
 * view). Actions is a tool you open on purpose, never a context's page.
 */
export const LIVE_FOLLOW: Record<FollowPage, TelemetryTab> = { foot: 'now', ship: 'now', ground: 'now', quantum: 'now', mining: 'now', salvage: 'now' };

/** What following does now: nothing, take this context as handled, look again in `ms`, or act on this context. */
export type FollowStep = { kind: 'none' } | { kind: 'adopt'; context: FollowPage } | { kind: 'wait'; ms: number } | { kind: 'go'; to: FollowPage };

export interface FollowInput {
  /** The switch is on and the page is shown. */
  on: boolean;
  /** What the player does now ([`followPage`]). */
  context: FollowPage | null;
  /** The context last acted on or picked over; null none (act on the next); undefined just opened (take the first as it is). */
  handled: FollowPage | null | undefined;
  /** When the page was last touched (ms), null for not since following started. */
  touchedAt: number | null;
  now: number;
  idleMs?: number;
}

export function followStep(o: FollowInput): FollowStep {
  if (o.context === null || o.context === o.handled) return { kind: 'none' };
  if (o.handled === undefined) return { kind: 'adopt', context: o.context };
  if (!o.on) return { kind: 'none' };
  const left = o.touchedAt === null ? 0 : o.touchedAt + (o.idleMs ?? FOLLOW_IDLE_MS) - o.now;
  return left > 0 ? { kind: 'wait', ms: left } : { kind: 'go', to: o.context };
}

/** What following remembers between steps: [`FollowInput`]'s `handled` and `touchedAt`. */
export interface FollowMarks {
  handled: FollowPage | null | undefined;
  touchedAt: number | null;
}

/**
 * The switch was turned on. Either way the context now is acted on (`handled` null). In the
 * window where it was pressed (`here`) at once: the press is not a touch. In the other window
 * (it hears of it through the `storage` event) its last touch stays, so it keeps the idle wait:
 * never a switch mid-interaction there.
 */
export const followTurnedOn = (m: FollowMarks, here: boolean): FollowMarks => ({ handled: null, touchedAt: here ? null : m.touchedAt });

/**
 * The page shows again in the same mount (Live telemetry after Missions & stats): it counts as
 * just opened, so its first context is taken as it is and it stays where you left it.
 */
export const followShown = (m: FollowMarks): FollowMarks => ({ handled: undefined, touchedAt: m.touchedAt });

/**
 * One look of `useFollow` (lib/stores/follow.svelte.ts), pure so tests can walk it: a page shown
 * again (`active` false -> true, the Actions page left) counts as just opened ([`followShown`]),
 * then [`followStep`] decides; `on` is the switch while the page is active. Returns the step and
 * the marks to keep (`handled` already moved on for `adopt` and `go`).
 */
export function followLook(
  m: FollowMarks,
  o: { active: boolean; wasActive: boolean; switchOn: boolean; context: FollowPage | null; now: number; idleMs?: number },
): { step: FollowStep; marks: FollowMarks } {
  let marks = o.active && !o.wasActive ? followShown(m) : m;
  const step = followStep({ on: o.switchOn && o.active, context: o.context, handled: marks.handled, touchedAt: marks.touchedAt, now: o.now, idleMs: o.idleMs });
  if (step.kind === 'adopt') marks = { ...marks, handled: step.context };
  else if (step.kind === 'go') marks = { ...marks, handled: step.to };
  return { step, marks };
}
