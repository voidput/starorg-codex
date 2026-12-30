/**
 * Ship lists that arrive by link (`starorg-codex://fleet/import?ships=...`, from RSI+ or any
 * website; the backend checks the link, src-tauri/src/fleetlink.rs): the payload guard, the text
 * for the import dialog's paste box, what the dialog does with a list that finds the user's own
 * work in it, and the watcher that fetches each list once. A list only fills the box: nothing is
 * checked, imported or saved before the user does it.
 *
 * What the store, the Ships screen and the import dialog decide about a list is here too, as plain
 * functions, so that tests/fleetlink.test.ts covers it.
 */
import type { FleetLink } from '@/lib/contract/open';

/** Most entries of a list, and characters of an entry (the backend's limits too). */
export const MAX_LINK_SHIPS = 200;
export const MAX_LINK_SHIP = 100;
/** A list the Ships screen could not show is dropped after this (`PENDING_TTL` in deeplink.rs). */
export const LINK_TTL_MS = 10 * 60_000;
/** How an entry starts: the backend's `char::is_alphanumeric` (tests/fixtures/fleet-link-starts.json). */
const STARTS_AS_NAME = /^[\p{Alphabetic}\p{N}]/u;

/**
 * The entries of a payload; null for anything the backend would not have let through (it checked
 * the link already: this only guards against a malformed payload).
 */
export function fleetLinkOf(l: unknown): string[] | null {
  const ships = l && typeof l === 'object' ? (l as { ships?: unknown }).ships : null;
  if (!Array.isArray(ships) || !ships.length || ships.length > MAX_LINK_SHIPS) return null;
  const ok = ships.every((s) => typeof s === 'string' && STARTS_AS_NAME.test(s) && !/[\p{Cc}\u2028\u2029]/u.test(s) && Array.from(s).length <= MAX_LINK_SHIP);
  return ok ? [...(ships as string[])] : null;
}

/**
 * The list as the paste box has it, one entry a line. The importer skips a line with one of
 * `, ; | "` as a row of some table, and matching ignores such marks, so they become spaces: the
 * name is then read and shows as matched or not matched.
 */
export function listText(ships: readonly string[]): string {
  return ships.map((s) => s.replace(/[,;|"]+/g, ' ').trim()).join('\n');
}

/** "1 entry", "3 entries". */
export function entriesOf(text: string): string {
  const n = text.split('\n').length;
  return `${n} ${n === 1 ? 'entry' : 'entries'}`;
}

/** Whether an edited box still has a line of the list: with none left, the text is all the user's. */
export function holdsList(text: string, list: string): boolean {
  const lines = new Set(list.split('\n'));
  return text.split('\n').some((l) => lines.has(l));
}

/** The dialog's box, and what it knows of a link's list in it. */
export interface LinkedBox {
  text: string;
  settled: string;
  /** The box holds a link's list, as it came or edited since. */
  linked: boolean;
}

/**
 * The box after the dialog closed. A link's list as it came goes, so it is not there when the dialog
 * opens again; one the user edited is their work and stays, as typed text does.
 */
export function boxAfterClose(box: LinkedBox): LinkedBox {
  return box.linked && box.text === box.settled ? { text: '', settled: '', linked: false } : box;
}

/** A list on its way to the Ships screen, and when the page got it (`Date.now()`). */
export interface WaitingList {
  ships: string[];
  at: number;
}

/** Whether a list waited too long. */
export function listExpired(w: WaitingList, now: number): boolean {
  return now - w.at >= LINK_TTL_MS;
}

/**
 * What the Ships screen does with a waiting list. `hold`: the page cannot show ships yet, or the
 * setup wizard is open. `wait`: another dialog is open; look again soon. `open`: open the import
 * dialog for it. `give`: that dialog is open and decides (`onArrival`).
 */
export function handOver(p: { ready: boolean; wizard: boolean; importOpen: boolean; otherDialog: boolean }): 'hold' | 'wait' | 'open' | 'give' {
  if (!p.ready || p.wizard) return 'hold';
  if (p.importOpen) return 'give';
  return p.otherDialog ? 'wait' : 'open';
}

/** What is in the import dialog when a list arrives. */
export interface ImportBox {
  mode: 'file' | 'paste' | 'starorg';
  text: string;
  /** Text that is nobody's unsaved work: the last link's list as it came, or a list imported already. */
  settled: string;
  /** A check's report is shown. */
  report: boolean;
  /** A file is being chosen, or a check or import runs. */
  busy: boolean;
}

/**
 * `fill`: nothing of the user's is in the way. `ask`: typed text, a chosen file, a report or a
 * running import stays, and the user picks. `same`: that very list is being worked on.
 */
export function onArrival(box: ImportBox, list: string): 'fill' | 'ask' | 'same' {
  const working = box.report || box.busy;
  if (box.mode === 'paste' && box.text === list) return working ? 'same' : 'fill';
  return working || (box.text.trim() !== '' && box.text !== box.settled) ? 'ask' : 'fill';
}

/** Where ship lists come from (`openApi.pendingFleetLink`, `api.onFleetLink`). */
export interface FleetLinkSource {
  pendingFleetLink(): Promise<FleetLink | null>;
  onFleetLink(cb: () => void): Promise<() => void>;
}

/**
 * Hand every list to `open`: the one waiting already (a cold start) and each one after it.
 * Fetching clears it, so a reload finds none and the same link clicked again arrives again.
 * Returns the stop function.
 */
export function watchFleetLinks(src: FleetLinkSource, open: (l: FleetLink) => void, fail: (e: unknown) => void = () => {}): () => void {
  let stopped = false;
  const fetch = async () => {
    try {
      const l = await src.pendingFleetLink();
      if (l && !stopped) open(l);
    } catch (e) {
      if (!stopped) fail(e);
    }
  };
  const unlisten = src.onFleetLink(() => void fetch());
  // Listen first, then look: a link arriving in between is fetched by one of the two.
  void unlisten.then(fetch, fail);
  return () => {
    stopped = true;
    void unlisten.then((u) => u()).catch(() => {});
  };
}
