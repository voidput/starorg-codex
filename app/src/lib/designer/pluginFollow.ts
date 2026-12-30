/**
 * When a window reads the plugins' declared values again (`plugin_values`,
 * docs/plans/specs/plugin-sandbox.md 22.11.1). The host reads and checks whole packages for that
 * answer, and its `plugins` event also comes for a plugin's status, several times a second. So the
 * event asks only where what is installed changed, and several asks in a row are one read, never
 * put off by the next. Timers are passed in; lib/stores/pluginValues.svelte.ts wires it to the
 * window. Pure; node tests (tests/designerpluginvalues.test.ts).
 */
import type { PluginList, PluginValueSource } from '../contract/plugins.ts';

/** The host sends its event after each of its passes that changed something: one read for a burst. */
export const SETTLE_MS = 300;

/** Which package files are installed. A repair of the same file counts too. */
export function installedKey(l: PluginList): string {
  const rows = Array.isArray(l?.plugins) ? l.plugins : [];
  return JSON.stringify([l?.packages?.list_unreadable, rows.map((p) => [p.id, p.package?.installed?.sha256, p.package?.installed?.installed_at])]);
}

export interface FollowDeps {
  read(): Promise<PluginValueSource[]>;
  /** A good answer that is not the one before. */
  took(v: PluginValueSource[]): void;
  setTimer(fn: () => void, ms: number): unknown;
}

export class SourcesFollow {
  #deps: FollowDeps;
  /** Null: the next event asks, whatever it says. */
  #key: string | null = null;
  #seen = '';
  #loads = 0;
  #armed = false;

  constructor(deps: FollowDeps) {
    this.#deps = deps;
  }

  /** The host's `plugins` event. */
  event(l: PluginList): void {
    const key = installedKey(l);
    if (key === this.#key) return;
    this.#key = key;
    this.ask();
  }

  /** Read soon. */
  ask(): void {
    if (this.#armed) return;
    this.#armed = true;
    this.#deps.setTimer(() => {
      this.#armed = false;
      void this.load();
    }, SETTLE_MS);
  }

  async load(): Promise<void> {
    const n = ++this.#loads;
    try {
      const got = await this.#deps.read();
      if (n !== this.#loads || !Array.isArray(got)) return;
      const seen = JSON.stringify(got);
      if (seen === this.#seen) return;
      this.#seen = seen;
      this.#deps.took(got);
    } catch {
      // Not served to this window, or the read failed: what was read before stays, and the next event asks again.
      this.#key = null;
    }
  }
}
