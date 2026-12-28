/**
 * What each window of the paired page keeps of its own: a PC with two monitors shows LAN view in
 * two windows, each with its own screen, and a refresh of one must not open the other's. Pure;
 * node tests (tests/remotescreens.test.ts).
 */
export type Store = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;

/** In the window's own storage: nothing is kept here, whatever the device's storage says. */
const NONE = '';

/**
 * `tab` (sessionStorage: this window, through a refresh) before `shared` (localStorage: the whole
 * device). A window's first read takes the device's value over as its own, so what another window
 * does later changes nothing here; every write goes to both, so a new window starts where the
 * last pick was. Either may be missing or refuse.
 */
export function windowStore(tab: Store | null, shared: Store | null): Store {
  const quiet = <T>(f: () => T): T | undefined => {
    try {
      return f();
    } catch {
      return undefined;
    }
  };
  return {
    getItem(k) {
      const mine = quiet(() => tab?.getItem(k)) ?? null;
      if (mine !== null) return mine === NONE ? null : mine;
      const v = quiet(() => shared?.getItem(k)) ?? null;
      quiet(() => tab?.setItem(k, v ?? NONE));
      return v;
    },
    setItem(k, v) {
      quiet(() => tab?.setItem(k, v));
      quiet(() => shared?.setItem(k, v));
    },
    removeItem(k) {
      quiet(() => tab?.setItem(k, NONE));
      quiet(() => shared?.removeItem(k));
    },
  };
}
