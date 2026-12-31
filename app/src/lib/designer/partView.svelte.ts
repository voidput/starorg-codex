/**
 * How one list of panels is shown (partList.ts `PartView`) and which of its groups are folded, as the
 * player left them on this PC (localStorage, one entry per list, read with `parseView`).
 */
import { FOLDED_KEY, VIEW_KEY, VIEW_START, parseFolded, parseView, toggleFolded, type PartView, type ViewPlace } from './partList';

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
function write(key: string, v: unknown): void {
  try {
    localStorage.setItem(key, JSON.stringify(v));
  } catch {
    /* storage blocked: remembered while the list is open */
  }
}

export class PartViewState {
  readonly place: ViewPlace;
  #view = $state.raw<PartView>(VIEW_START.panels);
  #folded = $state.raw<string[]>([]);

  constructor(place: ViewPlace) {
    this.place = place;
    this.#view = parseView(read(VIEW_KEY(place)), VIEW_START[place]);
    this.#folded = parseFolded(read(FOLDED_KEY(place)));
  }
  get now(): PartView {
    return this.#view;
  }
  set(change: Partial<PartView>): void {
    this.#view = { ...this.#view, ...change };
    write(VIEW_KEY(this.place), this.#view);
  }
  /** Every panel again: the filters off, the grouping and the order as they are. */
  showAll(): void {
    if (this.#view.sources.length || this.#view.unused) this.set({ sources: [], unused: false });
  }
  folded(id: string): boolean {
    return this.#folded.includes(id);
  }
  fold(id: string): void {
    this.#folded = toggleFolded(this.#folded, id);
    write(FOLDED_KEY(this.place), this.#folded);
  }
}
