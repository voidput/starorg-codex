/**
 * Open links in the UI (`starorg-codex://open/<screen>?q=<text>`; the backend checks the link,
 * src-tauri/src/openlink.rs): which screen a link names, the request a screen takes once, and
 * the watcher that hands every link to the app store (the one waiting from a cold start, then
 * each `open-link` event). A link only navigates and fills a search box.
 */
import type { OpenLink, OpenScreen } from '@/lib/contract/open';
import type { ScreenId } from '@/lib/nav';

/** The sidebar screen of each link screen (`missions` is Missions & stats). */
export const OPEN_SCREEN_ID: Record<OpenScreen, ScreenId> = {
  blueprints: 'blueprints',
  mining: 'mining',
  commodities: 'commodities',
  loot: 'loot',
  wikelo: 'wikelo',
  shops: 'shops',
  missions: 'tele-missions',
  navigation: 'nav',
};

/** Their names, as src-tauri/src/contract/open.rs has them (a Rust test compares them). */
export const OPEN_SCREEN_LABEL: Record<OpenScreen, string> = {
  blueprints: 'Blueprints',
  mining: 'Mining',
  commodities: 'Commodities',
  loot: 'Loot',
  wikelo: 'Wikelo',
  shops: 'Shops',
  missions: 'Missions & stats',
  navigation: 'Navigation',
};

/** The longest search a link fills in (the backend's limit too). */
export const MAX_OPEN_QUERY = 200;
/** Navigation takes a whole place link (`starorg-codex://nav/go?...`). */
const MAX_LINK = 2048;

/** A search for one screen, taken once by that screen (`AppState.takeOpenSearch`). */
export interface OpenRequest {
  screen: ScreenId;
  q: string;
}

/**
 * The screen and search of a link payload; null for anything that is not one (the backend
 * checked the link already: this only guards against a malformed payload). The search is
 * trimmed and cut to `MAX_OPEN_QUERY` characters.
 */
export function openRequestOf(l: unknown): OpenRequest | null {
  if (!l || typeof l !== 'object') return null;
  const { screen, q } = l as { screen?: unknown; q?: unknown };
  if (typeof screen !== 'string' || !Object.hasOwn(OPEN_SCREEN_ID, screen)) return null;
  const text = typeof q === 'string' ? Array.from(q.trim()).slice(0, screen === 'navigation' ? MAX_LINK : MAX_OPEN_QUERY).join('').trim() : '';
  return { screen: OPEN_SCREEN_ID[screen as OpenScreen], q: text };
}

/**
 * The search waiting for `screen`, or null (none, or one for another screen). Pure: the
 * store clears the request when this returns a string.
 */
export function searchFor(req: OpenRequest | null, screen: ScreenId): string | null {
  return req && req.screen === screen ? req.q : null;
}

/** Where open links come from (`openApi.pendingLink`, `api.onOpenLink`). */
export interface OpenLinkSource {
  pendingLink(): Promise<OpenLink | null>;
  onOpenLink(cb: (l: OpenLink) => void): Promise<() => void>;
}

/**
 * Hand every open link that reaches the app to `open`: the one waiting already (a cold start,
 * where the event fired before the page loaded) and each one after it. An event also takes
 * the waiting link, so it is not opened a second time on the next start; the newer of the two
 * wins. Returns the stop function.
 */
export function watchOpenLinks(src: OpenLinkSource, open: (l: OpenLink) => void, fail: (e: unknown) => void = () => {}): () => void {
  let stopped = false;
  const take = async (): Promise<OpenLink | null> => {
    try {
      return await src.pendingLink();
    } catch (e) {
      if (!stopped) fail(e);
      return null;
    }
  };
  const unlisten = src.onOpenLink((l) => {
    void take().then((p) => {
      if (!stopped) open(p ?? l);
    });
  });
  // Listen first, then look: a link arriving in between is taken by one of the two.
  void unlisten.then(
    () =>
      take().then((p) => {
        if (p && !stopped) open(p);
      }),
    fail,
  );
  return () => {
    stopped = true;
    void unlisten.then((u) => u()).catch(() => {});
  };
}
