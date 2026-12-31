/**
 * The cockpit guides the player picked in the overlay editor (lib/designer/cockpitZones.ts): the
 * ship, and the field of view, read from the game or typed. In this window's memory only: no design,
 * setting or stream holds them. Build on screen is handed them (stores/gameOverlay.svelte.ts).
 */
import { gameOverlayApi } from '@/lib/contract/gameOverlay';
import { telemetryApi } from '@/lib/contract/telemetry';
import { isCockpitShip, readFov, type CockpitGuide } from '@/lib/designer/cockpitZones';
import { gameScreen } from '@/lib/gameOverlayCard';
import { app } from '@/lib/stores/app.svelte';

class CockpitGuideState {
  /** Null: no guides. */
  ship = $state<string | null>(null);
  /** What the game saved, vertical degrees; null: it says none. Undefined: not answered yet. */
  game = $state<number | null | undefined>(undefined);
  /** The app could not look into the game's settings: `game` is null then, too. */
  unread = $state(false);
  /** The monitor the game overlay is for, its pixels: the game's number is for its shape. Null: not known. */
  screen = $state.raw<{ w: number; h: number } | null>(null);
  /** What the player typed, used only while the game says none. */
  typed = $state<number | null>(null);
  readonly fov = $derived<number | null>(this.game ?? this.typed);
  readonly guide = $derived<CockpitGuide | null>(this.ship ? { ship: this.ship, fov: this.fov } : null);

  #turn = 0;

  pick(id: string): void {
    this.ship = isCockpitShip(id) ? id : null;
  }
  /** Asks the app for the number of the channel chosen now, and for the monitor; nothing is read while no ship is picked. */
  async read(): Promise<void> {
    if (!this.ship) return;
    const turn = ++this.#turn;
    const target = app.target;
    const [got, screen] = await Promise.all([readFov(target ? gameOverlayApi.fov(target) : null), monitor()]);
    if (turn !== this.#turn) return;
    this.screen = screen;
    this.unread = got.unread;
    this.game = got.fov;
  }
}

async function monitor(): Promise<{ w: number; h: number } | null> {
  const [prefs, list] = await Promise.all([
    gameOverlayApi.status().then((s) => s.prefs, () => null),
    telemetryApi.displayMonitors().then((m) => m.monitors, () => []),
  ]);
  return gameScreen(prefs, Array.isArray(list) ? list : []);
}

export const cockpitGuide = new CockpitGuideState();
