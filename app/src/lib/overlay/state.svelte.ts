/**
 * The overlay page's one store: the stream's latest values, the cosmetics in force and the
 * alert cards on screen (at most 3; a card is dropped once it has faded). Nothing is kept beyond
 * the page.
 */
import { faceHits, newShip, nextMaker, nextPeak, shieldFaces } from './graphic.ts';
import { parseOptions } from './options.ts';
import { gateHits } from './motion.ts';
import type { MakerSeen } from '../makerTheme.ts';
import type { Card } from './cards.ts';
import type { BarData, Cosmetics, Link, MissionData, OverlayConfig, SessionData, WidgetName } from './types';

export { addCard, liveCards, STALE_GRACE_MS, type Card } from './cards.ts';


class OverlayState {
  /** Cosmetics from the app (`hello`, `config`); the page's own URL options win over them. */
  saved = $state<Cosmetics | null>(null);
  widgets = $state<WidgetName[]>([]);
  /** This overlay plays alert sounds (its switch on, and it shows alerts). */
  sound = $state(false);
  link = $state<Link>('idle');
  connected = $state(false);
  /** Disconnected for longer than the grace. */
  stale = $state(false);
  bar = $state<BarData | null>(null);
  mission = $state<MissionData | null>(null);
  session = $state<SessionData | null>(null);
  cards = $state<Card[]>([]);
  /** Per shield face: how many hits it has flashed for (a new number restarts the flash). */
  hits = $state<number[]>([]);
  /** When each face last flashed (ms): at most one flash per face per 2 s (motion.ts `gateHits`). */
  private hitAt: number[] = [];
  /** The highest speed seen since the ship changed (class, or boarding; the speed gauge's scale). */
  peak = $state(0);
  /** The ship maker kept for the frames (only while the app serves it: the maker accent). */
  maker = $state<MakerSeen | null>(null);
  url = '';

  /** A new `bar`: the values, plus the hit flashes, the speed scale and the kept maker. */
  setBar(b: BarData) {
    const prev = this.bar;
    const before = shieldFaces(prev).faces;
    const after = shieldFaces(b).faces;
    const same = this.hits.length === after.length;
    const g = gateHits(faceHits(before, after), same ? this.hitAt : [], typeof performance !== 'undefined' ? performance.now() : Date.now());
    this.hitAt = g.last;
    this.hits = after.map((_, i) => (same ? (this.hits[i] ?? 0) : 0) + (g.flash[i] ? 1 : 0));
    this.peak = nextPeak(newShip(prev, b) ? 0 : this.peak, b.speed);
    this.maker = nextMaker(this.maker, b.maker);
    this.bar = b;
  }

  get cosmetics(): Cosmetics | null {
    return this.saved ? parseOptions(this.url, this.saved) : null;
  }

  configure(c: OverlayConfig) {
    this.saved = c.cosmetics;
    this.widgets = Array.isArray(c.widgets) ? c.widgets : [];
    this.sound = c.sound === true && this.widgets.includes('alerts');
  }
}

export const overlay = new OverlayState();
