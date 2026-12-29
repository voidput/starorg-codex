/**
 * What the telemetry displays show, the display sets and the "Open cockpit" button
 * (docs/plans/specs/telemetry-interactive-cockpit.md section 7), for the main window. The rules
 * are lib/displaySets.ts; the windows themselves lib/stores/displayWin.svelte.ts.
 *
 * - `shows`: the screen design each display has (null: the classic pages), its own localStorage
 *   key, followed when the display changes it ("Classic pages").
 * - `themes`: the theme each is drawn in (null: the cockpit's own look), kept beside the screen.
 * - A display nobody picked a screen for opens with Full dashboard, once (`firstOpen`); every
 *   choice after that is kept, Classic pages too (`VIEW_CHOSEN_KEY`, written with the screen).
 * - Sets and what was opened last are this PC's (localStorage), never in the layouts file.
 * - A set's phones and tablets go through LAN view (`lan.deviceScreen`), as in the device's row.
 *   Nothing is turned on for them here: a line that cannot be carried out says why.
 * - One thing at a time (`displayWin.busy`), and nothing throws: what went wrong is a toast.
 */
import { toContractError } from '@/lib/contract/client';
import { telemetryApi } from '@/lib/contract/telemetry';
import { builtinDesignOf } from '@/lib/designer/builtins/designs';
import { missingScreen, writeScreen } from '@/lib/designer/screenChoice';
import { readTheme, writeTheme } from '@/lib/designer/themes';
import { designer } from '@/lib/designer/store.svelte';
import { VIEW_CHOSEN_KEY, VIEW_DESIGN_KEY, VIEW_THEME_KEY, viewWin } from '@/lib/designer/viewer';
import { DISPLAY_SLOTS, displayName, type DisplaySlot } from '@/lib/display';
import {
  DISPLAY_LAST_KEY,
  DISPLAY_SETS_KEY,
  FIRST_SCREEN,
  buttonDoes,
  devicesOf,
  entriesFromDevices,
  entriesFromOpen,
  firstOpen,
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
  usedBefore,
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
const readThemes = (): Record<DisplaySlot, string | null> => ({ 1: readTheme(viewWin(1)), 2: readTheme(viewWin(2)), 3: readTheme(viewWin(3)) });

/** The displays a screen was picked for, or a set opened: they keep Classic pages too. */
const readChosen = (): readonly DisplaySlot[] => DISPLAY_SLOTS.filter((s) => get(VIEW_DESIGN_KEY(viewWin(s))) !== null || get(VIEW_CHOSEN_KEY(viewWin(s))) !== null);
const NOT_KEPT = 'This window cannot store settings, so the display would not know which cockpit to show.';
const THEME_NOT_KEPT = 'This window cannot store settings, so the display keeps the theme it had.';

class Displays {
  shows = $state.raw(readShows());
  themes = $state.raw(readThemes());
  #chosen = $state.raw(readChosen());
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
      else if (DISPLAY_SLOTS.some((s) => e.key === VIEW_DESIGN_KEY(viewWin(s)) || e.key === VIEW_CHOSEN_KEY(viewWin(s)))) this.#read();
      else if (DISPLAY_SLOTS.some((s) => e.key === VIEW_THEME_KEY(viewWin(s)))) this.themes = readThemes();
    });
  }

  #read(): void {
    this.shows = readShows();
    this.#chosen = readChosen();
  }

  /** What a display shows, or opens with while it is closed: Full dashboard where nobody picked one yet (`#firstScreen`). */
  opensWith = (slot: DisplaySlot): string | null => this.shows[slot] ?? (displayWin.isOpen(slot) ? null : FIRST_SCREEN.id);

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

  /** What a display shows from now on (an open one switches at once). `name`: for when it is gone. False when it was not kept (storage blocked). */
  setScreen(slot: DisplaySlot, id: string | null, name: string | null = null): boolean {
    writeScreen(viewWin(slot), id, name);
    this.#read();
    return this.shows[slot] === id && this.#chosen.includes(slot);
  }

  /** The same picked by hand: says so when it was not kept. */
  pickScreen(slot: DisplaySlot, id: string | null, name: string | null = null): boolean {
    const ok = this.setScreen(slot, id, name);
    if (!ok) toast('error', `${displayName(slot)}: not changed`, NOT_KEPT);
    return ok;
  }

  /** The theme a display is drawn in from now on (an open one at once); null: the cockpit's own look. False when it was not kept (storage blocked). */
  setTheme(slot: DisplaySlot, theme: string | null): boolean {
    writeTheme(viewWin(slot), theme);
    this.themes = readThemes();
    return this.themes[slot] === theme;
  }

  /** The same picked by hand: says so when it was not kept. */
  pickTheme(slot: DisplaySlot, theme: string | null): boolean {
    const ok = this.setTheme(slot, theme);
    if (!ok) toast('error', `${displayName(slot)}: theme not changed`, THEME_NOT_KEPT);
    return ok;
  }

  /** A display about to open that nobody picked a screen for: Full dashboard, from now on. */
  #firstScreen(slot: DisplaySlot): void {
    if (displayWin.isOpen(slot)) return;
    const what = firstOpen({ screen: get(VIEW_DESIGN_KEY(viewWin(slot))), chosen: get(VIEW_CHOSEN_KEY(viewWin(slot))) !== null, used: usedBefore({ getItem: get }, slot) });
    if (what === 'keep') return;
    const kept = this.setScreen(slot, FIRST_SCREEN.id, FIRST_SCREEN.name);
    if (!kept) toast('warning', 'The display opens with Classic pages', NOT_KEPT);
    // Said once, and perhaps behind the game (the open when it starts): it stays until dismissed.
    else if (what === 'upgrade') toast('info', `The display opens with ${FIRST_SCREEN.name} now`, 'Its own pages from before cockpits (Classic pages) are no longer offered.', undefined, null);
  }

  async #run<T>(f: () => Promise<T>): Promise<T | null> {
    if (displayWin.busy) return null;
    displayWin.busy = true;
    try {
      return await f();
    } catch (e) {
      toast('error', 'Cockpit display', toContractError(e).message);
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
      this.#firstScreen(slot);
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
  async openScreen(id: string | null, name: string | null = null, theme?: string | null): Promise<void> {
    const there = displayWin.openSlots.find((s) => this.shows[s] === id);
    const slot = there ?? this.free;
    if (!slot) return;
    // Only brought to the front: it keeps the theme it has.
    await this.openOn(slot, id, name, there ? undefined : theme);
  }

  /** A screen on this display, in place of what it shows; it comes to the front. `theme` undefined: the display keeps its own. */
  async openOn(slot: DisplaySlot, id: string | null, name: string | null = null, theme?: string | null): Promise<void> {
    if (displayWin.busy || !this.pickScreen(slot, id, name)) return;
    if (theme !== undefined) this.pickTheme(slot, theme);
    await this.openSlot(slot);
  }

  /** The displays that are open with this screen. */
  openWith = (id: string | null): DisplaySlot[] => displayWin.openSlots.filter((s) => this.shows[s] === id);

  /** The screen on a paired phone or tablet (`devicesFor` lists the ones that can take it). */
  async sendTo(d: { id: string; name: string }, screen: { id: string; name: string }): Promise<void> {
    if (await lan.deviceScreen(d.id, screen.id)) {
      const now = lan.status?.devices.find((x) => x.id === d.id)?.connected;
      toast('success', `${screen.name} on ${d.name}`, now ? 'It opens now.' : 'It opens when the device comes back.');
      return;
    }
    toast('error', `${screen.name} not sent to ${d.name}`, lan.error ?? 'Not sent.');
    lan.error = null;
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
        if (!this.setScreen(slot, e.screen ?? FIRST_SCREEN.id, e.screen ? e.screen_name : FIRST_SCREEN.name)) {
          failed++;
          notes.push(`${displayName(slot)}: ${NOT_KEPT}`);
          continue;
        }
        if (e.theme !== undefined && !this.setTheme(slot, e.theme)) notes.push(`${displayName(slot)}: ${THEME_NOT_KEPT}`);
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
    this.#firstScreen(b.slot);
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
      }, (slot) => this.themes[slot]),
      ...entriesFromDevices(now, (id) => this.nameOf(id)),
    ];
  }
}

export const displays = new Displays();
