/**
 * What the telemetry displays show, the display sets and the "Open telemetry display" button
 * (docs/plans/specs/telemetry-interactive-cockpit.md section 7), for the main window. The rules
 * are lib/displaySets.ts; the windows themselves lib/stores/displayWin.svelte.ts.
 *
 * - `shows`: the screen design each display has (null: the classic pages), its own localStorage
 *   key, followed when the display changes it ("Classic pages").
 * - Sets and what was opened last are this PC's (localStorage), never in the layouts file.
 * - A set's phones and tablets go through LAN view (`lan.deviceScreen`), as in the device's row.
 *   Nothing is turned on for them here: a line that cannot be carried out says why.
 * - One thing at a time (`displayWin.busy`), and nothing throws: what went wrong is a toast.
 */
import { toContractError } from '@/lib/contract/client';
import { telemetryApi } from '@/lib/contract/telemetry';
import { builtinDesignOf } from '@/lib/designer/builtins/designs';
import { missingScreen, writeScreen } from '@/lib/designer/screenChoice';
import { designer } from '@/lib/designer/store.svelte';
import { VIEW_DESIGN_KEY, viewWin } from '@/lib/designer/viewer';
import { DISPLAY_SLOTS, displayName, type DisplaySlot } from '@/lib/display';
import {
  DISPLAY_LAST_KEY,
  DISPLAY_SETS_KEY,
  buttonDoes,
  devicesOf,
  entriesFromDevices,
  entriesFromOpen,
  freeSlot,
  lastValue,
  parseLast,
  pairedDevice,
  parseSets,
  placeEntry,
  putSet,
  sendDevices,
  setsJson,
  staysPut,
  windowsOf,
  type DeviceEntry,
  type DevicesSent,
  type DisplaySet,
  type DisplaySets,
  type LastOpened,
  type ScreensNow,
  type SetEntry,
  type WindowEntry,
} from '@/lib/displaySets';
import { readSaved, savedFrame, savePlaced } from '@/lib/displayWindow';
import { app } from '@/lib/stores/app.svelte';
import { displayWin } from '@/lib/stores/displayWin.svelte';
import { lan } from '@/lib/stores/lan.svelte';
import { toast } from '@/lib/stores/toast.svelte';

function get(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
function put(key: string, v: string): boolean {
  try {
    localStorage.setItem(key, v);
    return true;
  } catch {
    return false;
  }
}
const readShows = (): Record<DisplaySlot, string | null> => ({ 1: get(VIEW_DESIGN_KEY(viewWin(1))), 2: get(VIEW_DESIGN_KEY(viewWin(2))), 3: get(VIEW_DESIGN_KEY(viewWin(3))) });

class Displays {
  shows = $state.raw(readShows());
  #sets = $state.raw<DisplaySets>(parseSets(get(DISPLAY_SETS_KEY)));
  last = $state.raw<LastOpened>(parseLast(get(DISPLAY_LAST_KEY)));
  sets = $derived<DisplaySet[]>(this.#sets.sets);
  /** The saved sets were written by a newer app: shown as such, never written over. */
  newer = $derived(this.#sets.state === 'newer');
  /** What a click on the button does now. */
  button = $derived(buttonDoes(this.last, displayWin.openSlots, this.sets));
  /** Where a newly picked screen opens; null with every display open. */
  free = $derived(freeSlot(displayWin.openSlots));

  constructor() {
    if (typeof window === 'undefined') return;
    window.addEventListener('storage', (e) => {
      if (e.key === DISPLAY_SETS_KEY) this.#sets = parseSets(e.newValue);
      else if (e.key === DISPLAY_LAST_KEY) this.last = parseLast(e.newValue);
      else if (DISPLAY_SLOTS.some((s) => e.key === VIEW_DESIGN_KEY(viewWin(s)))) this.shows = readShows();
    });
  }

  /** The screen a display shows, by name: "Classic pages", "Flight", or "missing: ...". */
  screenName(slot: DisplaySlot): string {
    const id = this.shows[slot];
    return id ? (this.nameOf(id) ?? missingScreen(viewWin(slot), id) ?? 'Classic pages') : 'Classic pages';
  }
  /** A design's name; null when it is not there (or your designs are still being read). */
  nameOf(id: string): string | null {
    return (designer.shown.find((d) => d.id === id) ?? builtinDesignOf(id))?.name ?? null;
  }

  /** What a device line's screen is looked up in. */
  screensNow = $derived<ScreensNow>({
    read: designer.loaded && !designer.error,
    has: (id) => !!builtinDesignOf(id) || designer.designs.some((d) => d.id === id),
    fromPack: (id) => designer.packItems.some((it) => it.ref === id && !!it.screen),
  });

  #remember(l: LastOpened): void {
    this.last = l;
    put(DISPLAY_LAST_KEY, lastValue(l));
  }

  /** What a display shows from now on (an open one switches at once). `name`: for when it is gone. */
  setScreen(slot: DisplaySlot, id: string | null, name: string | null = null): void {
    writeScreen(viewWin(slot), id, name);
    this.shows = readShows();
  }

  async #run<T>(f: () => Promise<T>): Promise<T | null> {
    if (displayWin.busy) return null;
    displayWin.busy = true;
    try {
      return await f();
    } catch (e) {
      toast('error', 'Telemetry display', toContractError(e).message);
      return null;
    } finally {
      displayWin.busy = false;
    }
  }

  /** The button's click. */
  async toggle(): Promise<void> {
    const b = this.button;
    if (b.kind === 'close') await this.close(b.slots);
    else if (b.kind === 'open-set') await this.openSet(b.set);
    else await this.openSlot(b.slot);
  }

  async openSlot(slot: DisplaySlot): Promise<void> {
    await this.#run(async () => {
      await displayWin.openSlot(slot);
      this.#remember({ slot });
    });
  }

  async close(slots: readonly DisplaySlot[] = displayWin.openSlots): Promise<void> {
    await this.#run(async () => {
      for (const s of slots) await displayWin.closeSlot(s);
    });
  }

  /** The menu: a screen (null: the classic pages) on a display of its own, or to the front where it is already open. */
  async openScreen(id: string | null, name: string | null = null): Promise<void> {
    const there = displayWin.openSlots.find((s) => this.shows[s] === id);
    const slot = there ?? this.free;
    if (!slot) return;
    if (!there) this.setScreen(slot, id, name);
    await this.openSlot(slot);
  }

  /**
   * Open a set: window line n is display n, moved there if it is open; displays the set does not
   * list close (a set of devices only leaves them alone). Then its phones and tablets; others are
   * left alone. Every line is tried, and what is not as the set wants it is said. Returns the
   * displays it opened.
   */
  async openSet(set: DisplaySet, focus = true): Promise<DisplaySlot[]> {
    const done = await this.#run(async () => {
      const windows = windowsOf(set);
      const devices = devicesOf(set);
      const w = await this.#openWindows(windows, focus);
      const d = await this.#sendDevices(devices);
      this.#remember({ set: set.id });
      const notes = [...w.notes, ...d.notes].join('\n');
      const settings = d.lan ? { label: 'LAN view settings', run: () => { app.settingsSection = 'lan-view'; app.go('settings'); } } : undefined;
      if (w.failed + d.failed) toast('error', `${set.name}: not every display opened`, notes, settings);
      else if (w.notes.length) toast('warning', `${set.name} is open`, notes);
      else if (d.notes.length) toast('success', windows.length ? `${set.name} is open` : `${set.name} is sent`, notes);
      return w.used;
    });
    return done ?? [];
  }

  async #openWindows(entries: readonly WindowEntry[], focus: boolean): Promise<{ used: DisplaySlot[]; notes: string[]; failed: number }> {
    const used: DisplaySlot[] = [];
    const notes: string[] = [];
    let failed = 0;
    if (!entries.length) return { used, notes, failed };
    try {
      const [mons, open] = await Promise.all([telemetryApi.displayMonitors(), telemetryApi.displayWindows()]);
      const list = Array.isArray(mons.monitors) ? mons.monitors : [];
      for (const [i, e] of entries.entries()) {
        const slot = DISPLAY_SLOTS[i];
        if (!slot) break;
        used.push(slot);
        this.setScreen(slot, e.screen, e.screen_name);
        const missing = missingScreen(viewWin(slot), e.screen);
        if (missing) notes.push(`${displayName(slot)}: ${missing}.`);
        const p = placeEntry(e, readSaved(slot), savedFrame(slot), list);
        if (p.gone) notes.push(`${displayName(slot)}: ${e.monitor?.name ?? 'its monitor'} is not connected, so it opened windowed.`);
        const w = open.find((x) => x.slot === slot);
        if (w && staysPut(w, p, mons.can_place)) continue;
        savePlaced(slot, p.geometry, p.frame);
        try {
          displayWin.follow(await telemetryApi.displayOpen(p.req, { slot, focus, place: true }));
        } catch (err) {
          failed++;
          notes.push(`${displayName(slot)} did not open: ${toContractError(err).message}`);
        }
      }
      for (const s of displayWin.openSlots) if (!used.includes(s)) await displayWin.closeSlot(s);
    } catch (err) {
      failed++;
      notes.push(`Displays on this PC: ${toContractError(err).message}`);
    }
    return { used, notes, failed };
  }

  async #sendDevices(entries: readonly DeviceEntry[]): Promise<DevicesSent> {
    if (!entries.length) return { notes: [], failed: 0, lan: false };
    designer.ensure();
    if (!designer.loaded) await designer.loadPacks().then(() => designer.load());
    return sendDevices(entries, await lan.refresh(), this.screensNow, (id) => this.nameOf(id), async (e) => {
      if (await lan.deviceScreen(e.device, e.screen)) return { connected: !!pairedDevice(e, lan.status)?.connected };
      const refused = lan.error ?? 'Not sent.';
      // Said in the set's result; the LAN view card has nothing to add.
      lan.error = null;
      return { refused };
    });
  }

  /** What the button would open, without taking the focus (the open when the game starts). Throws the contract error; returns the displays opened. */
  async openLast(): Promise<DisplaySlot[]> {
    const b = buttonDoes(this.last, [], this.sets);
    if (b.kind === 'open-set') return this.openSet(b.set, false);
    if (b.kind !== 'open') return [];
    await displayWin.openSlot(b.slot, false);
    return [b.slot];
  }

  // ---- The sets themselves ------------------------------------------------------------------

  #save(sets: DisplaySet[]): boolean {
    if (this.newer || !put(DISPLAY_SETS_KEY, setsJson(sets))) return false;
    this.#sets = { state: 'ok', sets };
    return true;
  }
  /** False when it could not be saved. */
  saveSet = (set: DisplaySet): boolean => this.#save(putSet(this.sets, set));
  deleteSet = (id: string): boolean => this.#save(this.sets.filter((s) => s.id !== id));

  /** The lines of "Save what is open now as a set". Throws the contract error. */
  async openNow(): Promise<SetEntry[]> {
    const [windows, now] = await Promise.all([telemetryApi.displayWindows(), lan.refresh()]);
    return [
      ...entriesFromOpen(windows, (slot) => {
        const id = this.shows[slot];
        return id ? { id, name: this.screenName(slot).replace(/^missing: /, '') } : null;
      }),
      ...entriesFromDevices(now, (id) => this.nameOf(id)),
    ];
  }
}

export const displays = new Displays();
