/**
 * What a press on an indicator sends and says (docs/plans/specs/cockpit-controls.md, "Indicators that
 * press"): the pure half of elements/PressKey.svelte, tested by tests/designerpress.test.ts. The press
 * itself is the hold machine every key has (lib/cockpit/hold.ts); what it sends goes through the
 * window's controls store like any key's.
 *
 * - A tap action alone: a tap sends it.
 * - A hold action: held 0.6 s, letting go sends it. With no tap action a tap only says so. Let go after
 *   the ring began but before 0.6 s, nothing is sent: neither the hold nor, by mistake, the tap.
 * - A dangerous tap: held 1 s to arm, letting go sends it; no hold beside it. A dangerous hold never.
 * - A tap that would do the risky half of a switch (shields off: lib/cockpit/offHold.ts) is held instead,
 *   as on a key; with a hold action beside it that half cannot be sent from here.
 */
import { TAP_MAX_MS, type HoldMode, type HoldSend } from '../cockpit/hold.ts';
import { humanName } from '../telemetry.ts';
import { signalWords } from './catalog.ts';
import type { DrawElement, LampItem, Press } from './panel.ts';
import { defOf } from './pluginValues.ts';
import { evalRule, type RuleValues } from './rules.ts';
import { isMissing, readSignal, readingText, unitOf, whyMissing } from './values.ts';
import type { TelemetrySignals } from '../contract/telemetry.ts';

export interface PressPlan {
  mode: Extract<HoldMode, 'tap' | 'arm' | 'tap_on_hold_off'>;
  /** What a tap sends (in `arm`: what letting go while armed sends); null: a tap sends nothing. */
  tap: string | null;
  /** What a hold sends; null: nothing is held. */
  hold: string | null;
}

/** Null: nothing here can be sent. `risky`: what the action's hold would do (offHold.ts), null for a plain tap. */
export function pressPlan(p: Pick<Press, 'tap' | 'hold'>, o: { dangerous: (action: string) => boolean; risky: (action: string) => string | null }): PressPlan | null {
  const hold = p.hold && !o.dangerous(p.hold) ? p.hold : null;
  if (p.tap && o.dangerous(p.tap)) return { mode: 'arm', tap: p.tap, hold: null };
  if (p.tap && o.risky(p.tap) !== null) return { mode: 'tap_on_hold_off', tap: null, hold: hold ?? p.tap };
  if (hold) return { mode: 'tap_on_hold_off', tap: p.tap ?? null, hold };
  return p.tap ? { mode: 'tap', tap: p.tap, hold: null } : null;
}

/** The one action a step of the hold machine sends, or null. `heldFor`: how long it was down, ms. */
export function pressSends(plan: PressPlan, send: HoldSend, heldFor: number): { action: string; armed: boolean } | null {
  const one = (action: string | null, armed = false) => (action ? { action, armed } : null);
  switch (send.kind) {
    case 'tap':
      return plan.mode === 'arm' || (plan.hold && heldFor >= TAP_MAX_MS) ? null : one(plan.tap);
    case 'off':
      return one(plan.hold);
    case 'confirmed':
      return plan.mode === 'arm' ? one(plan.tap, true) : null;
    case 'click':
      // No finger behind it (a screen reader): the tap, or what is only held; a dangerous one asks in the dialog.
      return one(plan.tap ?? plan.hold);
    case 'hold':
      return null;
  }
}

/** What a press does, in words: "Press: Lights on / off. Hold 0.6 seconds: Gear up." `offOf`: why one of the two cannot be sent now. */
export function pressDoes(plan: PressPlan, offOf: (action: string) => string | null = () => null): string {
  const no = (action: string) => {
    const why = offOf(action);
    return why ? ` (${why})` : '';
  };
  if (plan.mode === 'arm') return `Hold 1 second to arm, then let go: ${humanName(plan.tap!)}.`;
  return [plan.tap ? `Press: ${humanName(plan.tap)}${no(plan.tap)}.` : '', plan.hold ? `Hold 0.6 seconds: ${humanName(plan.hold)}${no(plan.hold)}.` : ''].filter(Boolean).join(' ');
}

/** What an indicator is called and reads now, for a screen reader: "Shields: 80%". `figure`: it moves with every reading. */
export function pressReading(e: DrawElement | LampItem, values: TelemetrySignals | null, rule: RuleValues, now: number): { text: string; figure: boolean } {
  const lamp = !('kind' in e) || e.kind === 'lamp';
  const read = (id: string, map?: Record<string, string>, format?: Parameters<typeof unitOf>[1], unit?: string): string => {
    const def = defOf(id);
    const r = readSignal(values, id);
    // As the lamp itself: a switch never seen changing is not guessed.
    if (lamp && def?.family === 'control' && !def.verified) return 'unknown';
    if (isMissing(r)) return whyMissing(r, id);
    return [readingText(r, def, { map, format, now }), unit ?? unitOf(def, format)].filter(Boolean).join(' ');
  };
  if ('kind' in e && e.kind === 'levels') return { text: e.items.map((x) => `${x.label ?? signalWords(x.signal)}: ${read(x.signal)}`).join(', '), figure: true };
  if ('kind' in e && e.kind === 'steps') return { text: [e.label ?? 'Steps', e.steps.find((s) => evalRule(s.when, rule))?.label].filter(Boolean).join(': '), figure: false };
  if (!('signal' in e) || !e.signal) return { text: '', figure: false };
  const name = ('label' in e && e.label) || signalWords(e.signal);
  const text = read(e.signal, 'map' in e ? e.map : undefined, 'format' in e ? e.format : undefined, 'unit' in e ? e.unit : undefined);
  return { text: `${name}: ${text}`, figure: !lamp };
}
