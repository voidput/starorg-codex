/**
 * The four ways of sharing at a glance: on, off, needs attention, not in this build, or not known
 * yet. Read by the sidebar (which lists what is on) and
 * the Sharing page's rows. The bridge and the relay are plugins; LAN view and the stream overlay
 * have switches of their own.
 */
import type { ShareScreenId } from '@/lib/nav';
import { lanStatusLine } from '@/lib/lanView';
import { overlayBadge } from '@/lib/overlayCard';
import { BRIDGE_PLUGIN, RELAY_PLUGIN, pluginAbsent, pluginMark, stateLine } from '@/lib/plugins';
import { shareLine, type ShareState } from '@/lib/share';
import { lan } from './lan.svelte';
import { overlay } from './overlay.svelte';
import { plugins } from './plugins.svelte';

/** A state line's tones that ask for something. */
const WRONG: ReadonlySet<string> = new Set(['warning', 'destructive']);

function plugin(id: string): ShareState {
  const phase = plugins.phase(id);
  if (phase === 'loading') return { mark: 'loading', line: null };
  if (pluginAbsent(plugins.list, id)) return { mark: 'gone', line: null };
  const p = plugins.rows.find((x) => x.id === id);
  if (!p || !plugins.list) return { mark: 'on', line: null };
  const m = pluginMark(p, plugins.rows);
  return { mark: m.mark, line: p.enabled ? stateLine(p, plugins.list).text : null };
}

class ShareStates {
  readonly states = $derived.by((): Record<ShareScreenId, ShareState> => {
    const l = lan.status;
    const o = overlay.status;
    return {
      'share-bridge': plugin(BRIDGE_PLUGIN),
      'share-relay': plugin(RELAY_PLUGIN),
      'share-lan': !l ? { mark: 'loading', line: null } : !l.available ? { mark: 'gone', line: null } : !l.settings.enabled ? { mark: 'off', line: null } : { mark: WRONG.has(lanStatusLine(l).tone) ? 'attention' : 'on', line: l.error ?? lanStatusLine(l).text },
      'share-overlay': !o ? { mark: 'loading', line: null } : !o.available ? { mark: 'gone', line: null } : !o.enabled ? { mark: 'off', line: null } : { mark: o.error || WRONG.has(overlayBadge(o).tone) ? 'attention' : 'on', line: o.error ?? overlayBadge(o).label },
    };
  });
  /** Not in this build: no page for them in the sidebar. */
  readonly without = $derived((Object.keys(this.states) as ShareScreenId[]).filter((k) => this.states[k].mark === 'gone'));
  /** Off: the sidebar leaves them out, but for the stream overlay, which says it (lib/nav.ts). */
  readonly off = $derived((Object.keys(this.states) as ShareScreenId[]).filter((k) => this.states[k].mark === 'off'));
  /** Not read yet: not in the sidebar, so nothing shows there and goes again. */
  readonly unread = $derived((Object.keys(this.states) as ShareScreenId[]).filter((k) => this.states[k].mark === 'loading'));

  line(id: ShareScreenId): string {
    return this.states[id].line ?? shareLine(id);
  }

  /** Read what is not read yet, once. */
  ensure(): void {
    void plugins.ensure();
    lan.ensure();
    overlay.ensure();
  }
}

export const share = new ShareStates();
