/**
 * Refinery orders, app-wide (main window): the order list the Mining tab's card shows, and the
 * watcher that applies Game.log refinery notices to it (lib/refinery.ts, the pure rules).
 *
 * The list is in a file Rust owns (contract/refinery.ts), so the telemetry bridge can serve it.
 * It is read once at start; a list 2.0 kept in localStorage is moved into it then, and that copy
 * is deleted only after the save. Until it is read nothing is added or marked. When it cannot be
 * read or written, `problem` says so and the list lasts for this session.
 *
 * The watcher is started once by App.svelte, so a notice marks orders READY whichever screen is
 * open while the stream runs (the Live telemetry page, or the telemetry display window keeping
 * it running), not only while the Mining tab is shown. It runs at most as often as the Game.log
 * view changes (twice a second) and saves only when a new notice came. No game file is touched.
 */
import { untrack } from 'svelte';
import { toContractError } from '@/lib/contract/client';
import { refineryApi, type RefineryList } from '@/lib/contract/refinery';
import { applyRefineryEvents, clearOld, eventsKey, readOld, stationNames, takeOver, type RefineryOrder } from '@/lib/refinery';
import { telemetry } from './telemetry.svelte';

class RefineryState {
  /** Replaced whole on each change (every operation in lib/refinery.ts returns a new list). */
  orders = $state.raw<RefineryOrder[]>([]);
  /** The list was read (or could not be: see `problem`). */
  loaded = $state(false);
  /** Why the list is not kept, or null. */
  problem = $state<string | null>(null);
  /** The last "orders ready" message, for the card's live region. */
  announce = $state('');
  /** Game.log's view is there (the stream runs with "Read Game.log events" on). */
  watching = $derived(Array.isArray(telemetry.gamelog?.events));

  /** Applied notices. */
  private seen: string[] = [];
  /** The file may be written: it was read, and no newer version made it. */
  private keep = false;
  /** Saves go out one after another, so the newest list is the one that stays. */
  private saving: Promise<unknown> = Promise.resolve();
  private loading: Promise<void> | null = null;
  private stopWatch: (() => void) | null = null;

  save(list: RefineryOrder[]): void {
    this.orders = list;
    void this.write();
  }

  /** Save the list as it is now; false when it was not kept. */
  private write(): Promise<boolean> {
    if (!this.keep) return Promise.resolve(false);
    const req: RefineryList = { orders: this.orders, seen: this.seen };
    const done = this.saving.then(async () => {
      try {
        await refineryApi.save(req);
        this.problem = null;
        return true;
      } catch (e) {
        this.problem = `Your refinery orders could not be saved: ${toContractError(e).message}`;
        return false;
      }
    });
    this.saving = done;
    return done;
  }

  private async load(): Promise<void> {
    const old = readOld();
    try {
      const v = await refineryApi.get();
      this.orders = v.list.orders;
      this.seen = v.list.seen;
      this.keep = v.state !== 'newer';
      if (v.state === 'newer') this.problem = 'Your refinery orders were saved by a newer version of the app. Changes here last until you close it.';
      if (v.state === 'damaged') this.problem = 'The refinery orders file could not be read. The next change starts a new one and keeps a copy of the old file.';
    } catch (e) {
      this.problem = `Your refinery orders could not be read: ${toContractError(e).message} Changes here last until you close the app.`;
    }
    const moved = takeOver({ orders: this.orders, seen: this.seen }, old);
    if (moved) {
      this.orders = moved.list.orders;
      this.seen = moved.list.seen;
    }
    this.loaded = true;
    if (moved && (await this.write()) && !moved.left) clearOld();
  }

  /** Read the list, then start applying Game.log notices (once; the returned function stops it). */
  watch(): () => void {
    this.loading ??= this.load();
    if (!this.stopWatch) {
      this.stopWatch = $effect.root(() => {
        $effect(() => {
          const key = eventsKey(telemetry.gamelog?.events);
          if (!key || !this.loaded) return;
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
    this.save(r.orders);
    if (!r.marked.length) return;
    const where = stationNames(r.orders.filter((o) => r.marked.includes(o.id))).join(', ');
    this.announce = `${r.marked.length} refinery ${r.marked.length === 1 ? 'order' : 'orders'} ready at ${where}`;
  }
}

export const refinery = new RefineryState();
