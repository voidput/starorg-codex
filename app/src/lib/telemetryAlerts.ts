/**
 * Live telemetry alerts (experimental) in the webview: pure helpers, no DOM, so node tests load
 * them. The backend evaluates the rules (starorg_telemetry::alerts) and sends what fired with
 * the frame, each with its sound plan (soundPlan.ts; none unless the user chose sound). Here: the
 * audio queue (one alert at a time, priority, critical first), the recent list and how a rule's
 * threshold reads. The tone patterns live in alertTones.ts.
 */
import type { StatusTone } from './format';
import type { AlertSeverity, TelemetryAlert, TelemetryAlertRule, TelemetryAlertSettings, TelemetryNotifications, TelemetryRuleOverride } from './contract/telemetry';
import { hasSound } from './soundPlan.ts';

export { TONES, tonePattern, type TonePattern } from './alertTones.ts';

/** The notifications choice (Settings -> Add-ons -> Live telemetry -> Alerts and sounds, and the Live page's quick settings). */
export const NOTIFICATION_MODES: { id: TelemetryNotifications; label: string; hint: string }[] = [
  { id: 'off', label: 'Off', hint: 'No alerts are checked.' },
  { id: 'in_app', label: 'In app', hint: 'A toast and the Alerts panel on the Live telemetry page. Silent.' },
  { id: 'in_app_sound', label: 'In app + sound', hint: 'Also a sound: a tone made by the app, a spoken callout or your own file, chosen under Sounds.' },
];

/** The closed Alerts and sounds section in one line. */
export const alertsSummary = (m: TelemetryNotifications): string => NOTIFICATION_MODES.find((x) => x.id === m)?.label ?? '';

const RANK: Record<AlertSeverity, number> = { info: 0, warn: 1, critical: 2 };

/** Rough length of an alert's callout, ms. */
function speechMs(a: TelemetryAlert): number {
  const speech = a.plan ? a.plan.speech : a.speech;
  return 75 * (speech?.length ?? 0);
}

/**
 * Rough playback length of an alert (tone or own file, plus speech), ms, until it starts. An own
 * file's real length is known once it is decoded: `AlertAudioQueue.played` replaces the guess.
 */
export function estDuration(a: TelemetryAlert): number {
  return (a.plan?.file ? 3000 : 600) + speechMs(a);
}

/**
 * Rules that escalate one another, lowest stage first: the missile stages (lock, locked,
 * inbound; docs/telemetry-alerts.md). A higher stage drops a lower one still waiting and cuts
 * in over one still sounding, whatever their severities, so a callout never plays out of order
 * and the highest stage is never held back by a lower one.
 */
export const ESCALATIONS: readonly (readonly string[])[] = [['missile_lock', 'missile_locked', 'missile_incoming']];

/**
 * Rules that cut off whatever is playing and start at once, ahead of everything waiting: a fired
 * missile (voice pack lines run 4-5.5 s, so it must never wait behind another critical).
 */
export const CUTS_IN: ReadonlySet<string> = new Set(['missile_incoming']);

/** Whether rule `a` is a higher stage than rule `b` of the same escalation. */
export function escalates(a: string, b: string): boolean {
  for (const ladder of ESCALATIONS) {
    const i = ladder.indexOf(a);
    const j = ladder.indexOf(b);
    if (i >= 0 && j >= 0) return i > j;
  }
  return false;
}

/**
 * However late the pump ran, a waiting alert older than `ttlMs` plus this is dropped (a phone
 * locked or a PC asleep for minutes must not play old alerts on return), ms.
 */
export const STALE_CAP_MS = 20_000;
/** The same for the missile stages (`ESCALATIONS`, `CUTS_IN`): a stale missile callout is worse than none, ms. */
export const MISSILE_STALE_CAP_MS = 5_000;

/** Whether rule `rule` is one of the missile stages (an escalation ladder or a cut-in). */
export function isMissile(rule: string): boolean {
  return CUTS_IN.has(rule) || ESCALATIONS.some((l) => l.includes(rule));
}

export interface Queued {
  alert: TelemetryAlert;
  /** When it was queued (ms, the queue's clock). */
  t: number;
  /** Time it waited only because the pump ran late (a hidden window's throttled timer), ms: not counted toward `ttlMs`. */
  late?: number;
  /** A hangar or zone timer's alert: behind its own switch, so the Notifications choice never drops it (`dropRules`). */
  timer?: boolean;
}

/**
 * What a change of the alert settings silences: `all` on Mute, `rules` when Notifications is
 * not "In app + sound" (a timer alert ignores that choice: it has its own switch), else nothing.
 */
export function silencedBy(s: { notifications: string; sounds: { muted: boolean } }): 'all' | 'rules' | null {
  if (s.sounds.muted) return 'all';
  return s.notifications === 'in_app_sound' ? null : 'rules';
}

/**
 * sc-telemetry's AudioScheduler: one alert plays at a time and starts at least `gapMs` after the
 * last. Highest severity first, then oldest, except that a higher stage of an escalation
 * (`ESCALATIONS`) of the alert playing (or last played) goes before others of its severity. A
 * critical alert cuts off a lower one that is still playing and skips the gap unless the last
 * one was critical too; a higher stage cuts off and skips the gap for its lower stage too. A
 * `CUTS_IN` rule goes first and cuts off anything, with no gap. At most `max` wait; anything
 * that waited longer than `ttlMs` is dropped, and a newer alert of the same rule replaces a
 * waiting one. Waiting counts only while the pump could run: `wakeAt` remembers when it asked to
 * be called, and a call that comes later (a hidden or minimised window throttles timers to 1 s,
 * later to about a minute) does not count that delay, so an alert is not lost to a late timer.
 * That credit is capped: an alert older than `ttlMs` + `STALE_CAP_MS` (`MISSILE_STALE_CAP_MS`
 * for the missile stages) is dropped whatever the credit, so nothing plays minutes late after
 * a sleep or a locked phone.
 */
export class AlertAudioQueue {
  private queue: Queued[] = [];
  private lastStart = -Infinity;
  private playing: { alert: TelemetryAlert; severity: AlertSeverity; until: number; timer: boolean } | null = null;
  /** When the pump asked to run next (`wakeAt`), or null. */
  private due: number | null = null;

  readonly gapMs: number;
  readonly max: number;
  readonly ttlMs: number;

  constructor(gapMs = 2000, max = 6, ttlMs = 10_000) {
    this.gapMs = gapMs;
    this.max = max;
    this.ttlMs = ttlMs;
  }

  get size(): number {
    return this.queue.length;
  }

  /** `timer`: a hangar or zone timer's alert (kept by `dropRules`). */
  submit(alert: TelemetryAlert, now: number, timer = false): void {
    if (!hasSound(alert)) return;
    // A newer alert of the same rule replaces a waiting one; a higher stage drops lower ones.
    this.queue = this.queue.filter((q) => q.alert.rule !== alert.rule && !escalates(alert.rule, q.alert.rule));
    this.queue.push({ alert, t: now, ...(timer ? { timer } : {}) });
    while (this.queue.length > this.max) {
      // Drop the least important, oldest first.
      let low = 0;
      for (let i = 1; i < this.queue.length; i++) {
        const a = this.queue[i]!;
        const b = this.queue[low]!;
        if (RANK[a.alert.severity] < RANK[b.alert.severity] || (RANK[a.alert.severity] === RANK[b.alert.severity] && a.t < b.t)) low = i;
      }
      this.queue.splice(low, 1);
    }
  }

  clear(): void {
    this.queue = [];
  }

  /**
   * Drop the waiting rule alerts and keep the timers' (Notifications turned away from sound).
   * True when a rule alert still plays at `now`, so the caller stops the sound; a timer's that
   * plays goes on.
   */
  dropRules(now: number): boolean {
    this.queue = this.queue.filter((q) => q.timer);
    return !!this.playing && !this.playing.timer && now < this.playing.until;
  }

  /** The alert to start now and whether it cuts off the one playing, or null. */
  next(now: number): { alert: TelemetryAlert; preempt: boolean } | null {
    // Called later than asked: that delay was the timer's, not the alerts'.
    if (this.due !== null && now > this.due) {
      const due = this.due;
      for (const q of this.queue) q.late = (q.late ?? 0) + (now - Math.max(due, q.t));
    }
    this.due = null;
    this.queue = this.queue.filter((q) => {
      if (q.alert.test) return true;
      const age = now - q.t;
      const cap = isMissile(q.alert.rule) ? MISSILE_STALE_CAP_MS : STALE_CAP_MS;
      return age - (q.late ?? 0) <= this.ttlMs && age <= this.ttlMs + cap;
    });
    if (this.queue.length === 0) return null;
    let top = this.queue[0]!;
    for (const q of this.queue) {
      if (RANK[q.alert.severity] > RANK[top.alert.severity] || (RANK[q.alert.severity] === RANK[top.alert.severity] && q.t < top.t)) top = q;
    }
    // A higher stage of what is (or was last) playing goes first, unless something more severe waits.
    if (this.playing) {
      const playing = this.playing.alert.rule;
      const up = this.queue.find((q) => escalates(q.alert.rule, playing) && RANK[q.alert.severity] >= RANK[top.alert.severity]);
      if (up) top = up;
    }
    const cut = this.queue.find((q) => CUTS_IN.has(q.alert.rule));
    if (cut) top = cut;
    const cutsIn = CUTS_IN.has(top.alert.rule);
    const sev = RANK[top.alert.severity];
    const busy = this.playing && now < this.playing.until ? RANK[this.playing.severity] : null;
    const lastSev = this.playing ? RANK[this.playing.severity] : -1;
    const higherStage = !!this.playing && escalates(top.alert.rule, this.playing.alert.rule);
    let preempt = false;
    if (busy !== null) {
      if (!higherStage && !cutsIn && (sev <= busy || sev < RANK.critical)) return null;
      preempt = true;
    } else if (now - this.lastStart < this.gapMs && !(sev === RANK.critical && lastSev < sev) && !higherStage && !cutsIn) return null;
    this.queue = this.queue.filter((q) => q !== top);
    this.lastStart = now;
    this.playing = { alert: top.alert, severity: top.alert.severity, until: now + estDuration(top.alert), timer: !!top.timer };
    return { alert: top.alert, preempt };
  }

  /**
   * How long `alert`, started at `startedAt`, really plays (`ms` of tone or file; its callout is
   * added): an own file of 8 s holds the next alert back for 8 s, not the 3 s guessed. A voice
   * pack line's real end (`voiceEndMs`, from the start) replaces the callout's guess, and a tone
   * that stood in for words nothing could speak (`toneInstead`) leaves no callout to wait for.
   * `waitMs`: how much later than planned it sounded (a resume, a voice line waited for in vain),
   * so the next alert's tone never lands on the words. Ignored when another alert has started since.
   */
  played(alert: TelemetryAlert, startedAt: number, ms: number, voiceEndMs: number | null = null, toneInstead = false, waitMs = 0): void {
    if (this.playing?.alert !== alert) return;
    this.playing.until = startedAt + waitMs + (voiceEndMs !== null ? Math.max(ms, voiceEndMs) : toneInstead ? ms : ms + speechMs(alert));
  }

  /**
   * When `next` may have something again (ms), or null when nothing waits. Remembered as the
   * time the pump is due: a later `next` does not count the difference toward `ttlMs`.
   */
  wakeAt(now: number): number | null {
    if (this.queue.length === 0) {
      this.due = null;
      return null;
    }
    this.due = Math.max(now + 50, this.lastStart + this.gapMs, this.playing?.until ?? 0);
    return this.due;
  }
}

export function severityTone(s: AlertSeverity): StatusTone {
  return s === 'critical' ? 'destructive' : s === 'warn' ? 'warning' : 'info';
}

export function severityLabel(s: AlertSeverity): string {
  return s === 'critical' ? 'Critical' : s === 'warn' ? 'Warning' : 'Info';
}

/** New alerts in front, the list cut at `max`. */
export function mergeRecent(list: readonly TelemetryAlert[], fired: readonly TelemetryAlert[], max: number): TelemetryAlert[] {
  if (fired.length === 0) return list as TelemetryAlert[];
  return [...[...fired].reverse(), ...list].slice(0, max);
}

/** A threshold as the user reads and types it: a fraction as a percentage. */
export function toShown(rule: Pick<TelemetryAlertRule, 'unit'>, v: number | null): number | null {
  if (v === null) return null;
  return rule.unit === 'fraction' ? Math.round(v * 1000) / 10 : v;
}

export function fromShown(rule: Pick<TelemetryAlertRule, 'unit'>, v: number): number {
  return rule.unit === 'fraction' ? Math.round(v * 10) / 1000 : v;
}

export function unitSuffix(rule: Pick<TelemetryAlertRule, 'unit'>): string {
  return rule.unit === 'fraction' ? '%' : '';
}

/** "≤ 25 % (again above 35 %)" for a threshold rule, else null. */
export function thresholdText(rule: TelemetryAlertRule): string | null {
  if (rule.threshold === null || !rule.op) return null;
  const op = { '<': '<', '<=': '≤', '>': '>', '>=': '≥', '==': '=', '!=': '≠' }[rule.op] ?? rule.op;
  const u = unitSuffix(rule);
  const s = `${op} ${toShown(rule, rule.threshold)}${u}`;
  if (rule.rearm === null) return s;
  const below = rule.op === '<' || rule.op === '<=';
  return `${s} (arms again ${below ? 'above' : 'below'} ${toShown(rule, rule.rearm)}${u})`;
}

export function isChanged(rule: TelemetryAlertRule): boolean {
  return rule.enabled !== rule.default_enabled || rule.cooldown_s !== rule.default_cooldown_s || rule.threshold !== rule.default_threshold || rule.rearm !== rule.default_rearm;
}

const EMPTY: TelemetryRuleOverride = { enabled: null, cooldown_s: null, value: null, rearm: null };

/** The settings with one rule's override patched (a field back at its default drops out). */
export function withOverride(s: TelemetryAlertSettings, rule: TelemetryAlertRule, patch: Partial<TelemetryRuleOverride> | null): TelemetryAlertSettings {
  const overrides = { ...s.overrides };
  if (patch === null) delete overrides[rule.id];
  else {
    const o: TelemetryRuleOverride = { ...EMPTY, ...overrides[rule.id], ...patch };
    if (o.enabled === rule.default_enabled) o.enabled = null;
    if (o.cooldown_s === rule.default_cooldown_s) o.cooldown_s = null;
    if (o.value === rule.default_threshold && (o.rearm === null || o.rearm === rule.default_rearm)) {
      o.value = null;
      o.rearm = null;
    }
    if (o.enabled === null && o.cooldown_s === null && o.value === null && o.rearm === null) delete overrides[rule.id];
    else overrides[rule.id] = o;
  }
  return { ...s, overrides };
}

/** "14:03:07" in the user's locale. */
export function clockText(ms: number): string {
  return new Date(ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
}

const SEVERITY_RANK: Record<AlertSeverity, number> = { critical: 0, warn: 1, info: 2 };

/**
 * The rules whose condition holds in the latest frame (`active`), as the Now tab's "Holding
 * now" chips: the rule's description (`text` without its note in brackets, `description`
 * whole) and severity, the most severe first, unknown ids left out.
 */
export function heldRules(view: { rules: readonly TelemetryAlertRule[]; active: readonly string[] } | null | undefined): { id: string; text: string; description: string; severity: AlertSeverity }[] {
  if (!view || !Array.isArray(view.active) || !Array.isArray(view.rules)) return [];
  const by = new Map((view.rules as readonly TelemetryAlertRule[]).map((r) => [r.id, r]));
  return (view.active as readonly string[])
    .map((id) => by.get(id))
    .filter((r): r is TelemetryAlertRule => !!r)
    .map((r) => ({ id: r.id, text: r.description.split(' (')[0]!.trim() || r.description, description: r.description, severity: r.severity }))
    .sort((a, b) => SEVERITY_RANK[a.severity] - SEVERITY_RANK[b.severity]);
}

/** What the player needs from its host: the steps of an alert, and the audio itself (alertSound.ts). */
export interface PlayerHost {
  /** The steps this device plays for an alert (soundPlan.ts `playbackSteps`); empty: nothing. */
  steps(alert: TelemetryAlert): import('./soundPlan.ts').SoundStep[];
  play(steps: import('./soundPlan.ts').SoundStep[], severity: AlertSeverity): Promise<{ ms: number; voiceEndMs: number | null; toneInstead?: boolean; waitMs?: number }>;
  stopAll(): void;
  now?: () => number;
}

/**
 * The queue with its timer (`AlertAudioQueue` driven): what a page that plays alert sounds
 * runs, so one alert plays at a time, critical alerts and higher stages cut in (`stopAll`
 * first) and the next waits for the real length. The LAN view page uses it.
 */
export class AlertPlayer {
  readonly queue = new AlertAudioQueue();
  private timer: ReturnType<typeof setTimeout> | null = null;
  private readonly host: PlayerHost;

  constructor(host: PlayerHost) {
    this.host = host;
  }

  private now(): number {
    return this.host.now?.() ?? Date.now();
  }

  submit(list: readonly TelemetryAlert[]): void {
    for (const a of list) this.queue.submit(a, this.now());
    this.pump();
  }

  /** The page became visible or got focus: run what a throttled timer held back. */
  wake(): void {
    this.pump();
  }

  /** Stop everything and forget what waits (sound turned off). */
  stop(): void {
    this.queue.clear();
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    this.host.stopAll();
  }

  pump(): void {
    const now = this.now();
    const n = this.queue.next(now);
    if (n) {
      const steps = this.host.steps(n.alert);
      if (steps.length) {
        if (n.preempt) this.host.stopAll();
        void this.host.play(steps, n.alert.severity).then((p) => {
          this.queue.played(n.alert, now, p.ms, p.voiceEndMs, p.toneInstead ?? false, p.waitMs ?? 0);
          this.schedule();
        });
      }
    }
    this.schedule();
  }

  private schedule(): void {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    const at = this.queue.wakeAt(this.now());
    if (at !== null) this.timer = setTimeout(() => this.pump(), Math.max(50, at - this.now()));
  }
}

/** Whether a rule is one the words of `query` name: each is in its id, what it says or its severity. */
export function ruleMatches(r: Pick<TelemetryAlertRule, 'id' | 'description' | 'severity'>, query: string): boolean {
  const text = `${r.id} ${r.id.replace(/[._-]/g, ' ')} ${r.description} ${severityLabel(r.severity)}`.toLowerCase();
  return query.toLowerCase().split(/\s+/).every((w) => text.includes(w));
}

/** A rule's id as words: `shield_face_down` reads "Shield face down". */
export function ruleTitle(id: string): string {
  const t = id.replace(/[._-]+/g, ' ').trim();
  return t.charAt(0).toUpperCase() + t.slice(1);
}
