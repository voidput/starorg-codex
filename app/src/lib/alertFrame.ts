/**
 * The alert edge frame (AlertFrame.svelte; docs/user-guide.md, Live telemetry): a 5 px border
 * round the whole window in the colour of the alert that fired, on the display window and on
 * LAN view's paired page. Pure rules, unit-tested in tests/alertframe.test.ts.
 *
 * As the telemetry tile of the touch-display widgets does it: the edge steps between bright and
 * dim every 200 ms a fixed number of times (critical 8, warning 4, info 2: so 4, 2 and 1 bright
 * blinks), then holds still, dim, until the alert's own time is up (6, 5, 4 s), then it goes.
 * Nothing loops. Under `prefers-reduced-motion` it does not blink: the edge shows steady for the
 * same time.
 *
 * Flashing (WCAG 2.3.1, at most 3 flashes in any second): one blink is a bright step and a dim
 * step, 400 ms, so a blink starts at most every 400 ms. A restart never starts a blink sooner
 * than one cycle after the last one that started: inside that window its blink waits
 * (`delayMs`), so a burst of alerts still gives at most 3 bright starts a second.
 *
 * It follows alerts as they fire, never frames: the PC's rules fire an alert again only after
 * its own cooldown, so a repeating alert restarts the frame at that pace and no faster. A newer
 * alert as severe or more restarts it in its colour; a lesser one while it shows leaves it.
 *
 * With it goes one line of words, the alert's own (AlertNow.svelte, `nextNow`): the same choice of
 * alert, shown 6, 4 or 3 s, closed by a tap.
 */
import type { AlertSeverity, TelemetryAlert } from './contract/telemetry.ts';

/** Steps of the blink (bright, dim, bright...), by severity. */
export const FRAME_PULSES: Readonly<Record<AlertSeverity, number>> = { critical: 8, warn: 4, info: 2 };
/** One step of the blink; a bright start comes every 2 steps (400 ms: 2.5 a second). */
export const PULSE_STEP_MS = 200;
/** How long the frame shows in all, blink included. */
export const FRAME_SHOW_MS: Readonly<Record<AlertSeverity, number>> = { critical: 6000, warn: 5000, info: 4000 };

const RANK: Readonly<Record<AlertSeverity, number>> = { info: 0, warn: 1, critical: 2 };
const known = (s: unknown): s is AlertSeverity => s === 'info' || s === 'warn' || s === 'critical';

/** An alert that fired, as the frame takes it; `seq` rises with each one handed over. */
export interface FrameFire {
  seq: number;
  rule: string;
  severity: AlertSeverity;
}

/** The frame showing: its colour, which fire started it, when its blink starts (ms; after
 *  `delayMs` from when it was made, to keep the flash rate) and when it goes (ms). */
export interface FrameShown {
  seq: number;
  rule: string;
  severity: AlertSeverity;
  start: number;
  delayMs: number;
  until: number;
}

/** When the last bright start of a frame's blink happened by `now` (null: none yet). */
function lastOnset(f: FrameShown, now: number): number | null {
  if (now < f.start) return null;
  const cycle = 2 * PULSE_STEP_MS;
  const k = Math.min(FRAME_PULSES[f.severity] / 2 - 1, Math.floor((now - f.start) / cycle));
  return f.start + k * cycle;
}

/** How the frame moves: steps of the blink (0: none), the step's length, the whole time shown. */
export interface FrameMotion {
  pulses: number;
  stepMs: number;
  showMs: number;
}

/**
 * The most severe of the alerts that fired with one event (the first of the most severe), or
 * null when none shows: a Game.log event's sound (`sound_only`) has no banner and no frame.
 */
export function topFired(fired: readonly Pick<TelemetryAlert, 'rule' | 'severity' | 'sound_only' | 'text'>[]): { rule: string; severity: AlertSeverity; text: string } | null {
  let top: { rule: string; severity: AlertSeverity; text: string } | null = null;
  for (const a of Array.isArray(fired) ? fired : []) {
    if (a.sound_only || !known(a.severity)) continue;
    const sev: AlertSeverity = a.severity;
    if (!top || RANK[sev] > RANK[top.severity]) top = { rule: a.rule, severity: sev, text: a.text };
  }
  return top;
}

/**
 * The frame after `fire` at `now`: the same fire again (its `seq` already shown) changes
 * nothing; a lesser alert while a more severe frame still shows leaves that frame; otherwise the
 * new alert's frame starts over. A frame whose time is up is gone (null).
 */
export function nextFrame(cur: FrameShown | null, fire: FrameFire | null, now: number): FrameShown | null {
  const live = cur && cur.until > now ? cur : null;
  if (!fire || !known(fire.severity)) return live;
  if (live && fire.seq === live.seq) return live;
  if (live && RANK[fire.severity] < RANK[live.severity]) return live;
  // Not sooner than one cycle after the running frame's last bright start. A frame still waiting
  // to start never blinked: the new one takes its slot (so a burst does not push it further).
  let start = now;
  if (live && now < live.start) start = live.start;
  else if (live) start = Math.max(now, (lastOnset(live, now) ?? now) + 2 * PULSE_STEP_MS);
  return { seq: fire.seq, rule: fire.rule, severity: fire.severity, start, delayMs: start - now, until: start + FRAME_SHOW_MS[fire.severity] };
}

/** The frame's motion for a severity; `reduced`: no blink, steady for the same time. */
export function frameMotion(severity: AlertSeverity, reduced: boolean): FrameMotion {
  return { pulses: reduced ? 0 : FRAME_PULSES[severity], stepMs: PULSE_STEP_MS, showMs: FRAME_SHOW_MS[severity] };
}

// ---- The alert in words ----------------------------------------------------------------------------

/** How long the words show. */
export const NOW_SHOW_MS: Readonly<Record<AlertSeverity, number>> = { critical: 6000, warn: 4000, info: 3000 };
/** A tap within this of the words appearing was meant for what is under them. */
export const NOW_TAP_AFTER_MS = 400;
/** The severity in a word: never told by the colour alone. */
export const SEVERITY_WORD: Readonly<Record<AlertSeverity, string>> = { critical: 'Critical', warn: 'Warning', info: 'Notice' };

/** An alert that fired with its words, and when it came (Unix ms). */
export interface NowFire extends FrameFire {
  text: string;
  at: number;
}

export interface NowShown {
  seq: number;
  severity: AlertSeverity;
  text: string;
  until: number;
}

/**
 * The words after `fire` at `now`: a newer alert as severe or more takes the place of the one
 * showing, a lesser one waits for nothing (it is in the sound and the Alerts panel), one that came
 * longer ago than its time (a page opened since) is not shown again.
 */
export function nextNow(cur: NowShown | null, fire: NowFire | null, now: number): NowShown | null {
  const live = cur && cur.until > now ? cur : null;
  if (!fire || !known(fire.severity) || !fire.text) return live;
  if (live && (fire.seq === live.seq || RANK[fire.severity] < RANK[live.severity])) return live;
  const until = fire.at + NOW_SHOW_MS[fire.severity];
  return until > now ? { seq: fire.seq, severity: fire.severity, text: fire.text, until } : live;
}
