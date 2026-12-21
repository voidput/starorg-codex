/**
 * What the paired page (LAN view; docs/plans/specs/telemetry-lan-view.md) shows differently
 * from the display window. Pure helpers, unit-tested in tests/lanremote.test.ts.
 */
import type { StatusHero } from '../telemetry';

/** Waits before each new try of the event stream after a drop (the last one repeats). */
export const RECONNECT_MS = [1000, 2000, 5000, 10_000] as const;

/** The wait before try `attempt` (0: the first after a drop). */
export function reconnectDelay(attempt: number): number {
  return RECONNECT_MS[Math.min(Math.max(0, attempt), RECONNECT_MS.length - 1)]!;
}

/**
 * The cockpit's standby on a paired device: no Start or Open Settings button and none of the
 * PC's setup steps (a device starts and sets up nothing); the action is named as a step to
 * take on the PC instead.
 */
export function remoteHero(hero: StatusHero | null): StatusHero | null {
  if (!hero || (!hero.action && hero.steps.length === 0)) return hero;
  const onPc = hero.action === 'start' ? 'Start it on the PC.' : hero.action === 'settings' ? 'Change it in Settings on the PC.' : '';
  return { ...hero, action: null, steps: [], detail: [hero.detail, onPc].filter(Boolean).join(' ') };
}
