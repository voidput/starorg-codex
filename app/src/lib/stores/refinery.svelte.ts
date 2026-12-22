/**
 * Refinery orders, app-wide (main window): the order list the Mining tab's card shows, and the
 * watcher that applies Game.log refinery notices to it (lib/refinery.ts, the pure rules).
 *
 * The watcher is started once by App.svelte, so a notice marks orders READY whichever screen is
 * open while the stream runs (the Live telemetry page, or the telemetry display window keeping
 * it running), not only while the Mining tab is shown. It runs at most as often as the Game.log
 * view changes (twice a second) and stores the applied-notice list only when a new notice came.
 * Nothing is read when the stream is off; no game file is touched.
 */
import { untrack } from 'svelte';
import { applyRefineryEvents, eventsKey, readOrders, readSeen, stationNames, writeOrders, writeSeen, type RefineryOrder } from '@/lib/refinery';
import { telemetry } from './telemetry.svelte';

class RefineryState {
  /** Replaced whole on each change (every operation in lib/refinery.ts returns a new list). */
  orders = $state.raw<RefineryOrder[]>(readOrders());
  /** The last "orders ready" message, for the card's live region. */
  announce = $state('');
  /** Game.log's view is there (the stream runs with "Read Game.log events" on). */
  watching = $derived(Array.isArray(telemetry.gamelog?.events));

  /** Applied notices, kept in memory; written to storage only when a new one comes. */
  private seen: string[] = readSeen();
  private stopWatch: (() => void) | null = null;

  save(list: RefineryOrder[]): void {
    this.orders = list;
    writeOrders(list);
  }

  /** Start applying Game.log notices (once; the returned function stops it). */
  watch(): () => void {
    if (!this.stopWatch) {
      this.stopWatch = $effect.root(() => {
        $effect(() => {
          const key = eventsKey(telemetry.gamelog?.events);
          if (!key) return;
          untrack(() => this.apply());
        });
      });
    }
    return () => {
      this.stopWatch?.();
      this.stopWatch = null;
    };
  }

  private apply(): void {
    const r = applyRefineryEvents(this.orders, telemetry.gamelog?.events, this.seen);
    if (!r.fresh) return;
    this.seen = r.seen;
    writeSeen(r.seen);
    if (!r.marked.length) return;
    this.save(r.orders);
    const where = stationNames(r.orders.filter((o) => r.marked.includes(o.id))).join(', ');
    this.announce = `${r.marked.length} refinery ${r.marked.length === 1 ? 'order' : 'orders'} ready at ${where}`;
  }
}

export const refinery = new RefineryState();
