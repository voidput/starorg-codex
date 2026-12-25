/**
 * The helmet's air check (docs/plans/specs/telemetry-interactive-cockpit.md, "Helmet and air"):
 * taking the helmet off where there is no air can kill, so the key says so and the press asks once
 * more. Pure (tests/helmetair.test.ts); the one call site of the question is `controls.tap`
 * (lib/stores/controls.svelte.ts), which every button and panel key goes through, on the PC and on
 * a paired device alike. It decides in the page only: nothing about it is sent.
 *
 * - The game does not say whether the helmet is on, so the check holds whichever way the press goes.
 * - It asks when the last air reading says not breathable, and in open space (EVA) unless a reading
 *   says the air there is good.
 * - Good air, or no reading: the press goes as always, and nothing calls the air safe.
 */
import type { TelemetryFrame } from '../contract/telemetry.ts';

/** The game's one helmet action (on and off in one). */
export const HELMET_ACTION = 'toggleEquipHelmet';

export interface AirWarning {
  /** On the key. */
  word: string;
  title: string;
  description: string;
}

const MAY_KILL = 'If your helmet is on, this takes it off, and without air you die. The game does not say whether it is on.';

/** Why `action` needs a second look at the air now; null: press as always. */
export function airWarning(action: string, frame: Pick<TelemetryFrame, 'raw' | 'snapshot'> | null | undefined): AirWarning | null {
  if (action !== HELMET_ACTION || !frame) return null;
  const actor = (frame.raw as { actor?: { environment?: { breathable_atmosphere?: unknown } | null } | null } | null)?.actor;
  const air = actor?.environment?.breathable_atmosphere;
  if (air === false) return { word: 'No air here', title: 'No air here', description: `The last reading says the air here is not breathable. ${MAY_KILL}` };
  if (air !== true && frame.snapshot?.actor?.locomotion === 'eva') return { word: 'Open space', title: 'You are in open space', description: `The game sends no air reading here. ${MAY_KILL}` };
  return null;
}
