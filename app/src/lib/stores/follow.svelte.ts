/**
 * "Follow what I'm doing" with runes (the rules are lib/follow.ts): the switch, one value for
 * both windows (localStorage, followed through the `storage` event), and `useFollow`, which a
 * page calls while it initialises to switch itself to the context's page.
 */
import { untrack } from 'svelte';
import { DISPLAY_FOLLOW_KEY, followShown, followStep, followTurnedOn, parseFollow } from '@/lib/follow';
import { followPage, type FollowPage } from '@/lib/followPage';
import { telemetry } from '@/lib/stores/telemetry.svelte';

function read(): boolean {
  try {
    return parseFollow(localStorage.getItem(DISPLAY_FOLLOW_KEY));
  } catch {
    return false;
  }
}

class FollowSetting {
  /** Off by default. */
  on = $state(read());
  /** Bumped each time this window turns it on (`set`), never by the other window's change. */
  turnedOnHere = $state(0);

  constructor() {
    if (typeof window === 'undefined') return;
    // The other window changed it (the display's bar, or Cockpit > Display window).
    window.addEventListener('storage', (e) => {
      if (e.key === DISPLAY_FOLLOW_KEY) this.on = parseFollow(e.newValue);
    });
  }

  /** Turn it on or off; false when it could not be saved (it still holds in this window). */
  set(on: boolean): boolean {
    if (on && !this.on) this.turnedOnHere++;
    this.on = on;
    try {
      localStorage.setItem(DISPLAY_FOLLOW_KEY, on ? '1' : '0');
      return true;
    } catch {
      return false;
    }
  }
}

export const followSetting = new FollowSetting();

/** What the player does now, from the live stream (null in a replay: nothing to follow). */
export function liveFollowPage(): FollowPage | null {
  return telemetry.replay ? null : followPage(telemetry.context, telemetry.frame?.snapshot);
}

/**
 * Follow the player on this page: `go` shows the page for a context once the page has not been
 * touched (a press, a key, a wheel anywhere in the window) for 10 s. The first context after it
 * opens, or shows again in the same mount (`active` false -> true), is taken as it is: the page
 * stays where you left it. Turning the switch on follows at once in the window where it was
 * pressed; the other window keeps its idle wait. `active`: the page is shown (the switch is read
 * here). Call the returned `picked` on every manual page pick: following
 * waits for the context to change. Call while a component initialises (it uses `$effect`).
 */
export function useFollow(o: { active: () => boolean; go: (to: FollowPage) => void }): { picked: () => void } {
  /** The context acted on or picked over; undefined until the first one, taken as it is. */
  let handled: FollowPage | null | undefined = undefined;
  /** The last touch; null: none since following was turned on. */
  let touchedAt: number | null = null;
  /** Bumped when a wait ends, to look again. */
  let tick = $state(0);
  const context = $derived(liveFollowPage());
  const on = $derived(followSetting.on && o.active());

  // Turned on (not opened with it on): the context now is followed, at once in the window where
  // it was pressed, after the idle wait in the other one (`followTurnedOn`).
  let wasOn = followSetting.on;
  let seenHere = followSetting.turnedOnHere;
  $effect(() => {
    const now = followSetting.on;
    const here = followSetting.turnedOnHere;
    if (now && !wasOn) ({ handled, touchedAt } = followTurnedOn({ handled, touchedAt }, here !== seenHere));
    wasOn = now;
    seenHere = here;
  });

  $effect(() => {
    if (typeof window === 'undefined') return;
    const touch = () => (touchedAt = Date.now());
    const opts = { capture: true, passive: true } as const;
    const kinds = ['pointerdown', 'keydown', 'wheel', 'touchstart'] as const;
    for (const k of kinds) window.addEventListener(k, touch, opts);
    return () => {
      for (const k of kinds) window.removeEventListener(k, touch, opts);
    };
  });

  /** Whether the page showed at the last look: shown again in the same mount counts as opened. */
  let wasActive = false;
  $effect(() => {
    void tick;
    const active = o.active();
    if (active && !wasActive) ({ handled, touchedAt } = followShown({ handled, touchedAt }));
    wasActive = active;
    const step = followStep({ on, context, handled, touchedAt, now: Date.now() });
    if (step.kind === 'adopt') {
      handled = step.context;
    } else if (step.kind === 'go') {
      handled = step.to;
      untrack(() => o.go(step.to));
    } else if (step.kind === 'wait') {
      const id = setTimeout(() => tick++, step.ms + 50);
      return () => clearTimeout(id);
    }
  });

  return {
    picked: () => {
      handled = untrack(() => context);
      touchedAt = Date.now();
    },
  };
}
