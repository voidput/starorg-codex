/**
 * Puts the ship maker theme (lib/makerTheme.ts; docs/plans/specs/maker-theme.md) on <html>:
 * `data-maker` (the maker id), `data-maker-border` (the frame shape) and the `--maker-*`
 * custom properties that app/src/styles/maker-borders.css maps onto the accent and the frames.
 * Nothing is set while the setting is Default or no ship with a style is known: the normal
 * theme shows.
 *
 * Each root calls `useMakerTheme` once, during its component init:
 * - the main window and the telemetry display window read the setting from `data-maker-accent`
 *   (lib/theme.ts `applyAppearance`; the display window gets it through the `storage` event)
 *   and the ship from their own telemetry stream;
 * - LAN view's paired page (`remote: true`) has no settings: the PC says Auto or not, and which
 *   maker it sees, in each event's `maker` (lan/project.rs). The hysteresis is the same.
 */
import { untrack } from 'svelte';
import { activeMaker, makerRootState, nextKept, resolveSeen, type KeptMaker, type MakerAccentMode, type MakerId } from './makerTheme';
import { telemetry } from './stores/telemetry.svelte';

function readMode(): MakerAccentMode {
  if (typeof document === 'undefined') return 'default';
  return document.documentElement.dataset.makerAccent === 'auto' ? 'auto' : 'default';
}

/** Set or clear the maker on <html> (`makerRootState`: every key, set or removed). */
export function setMakerOnRoot(id: MakerId | null): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  const st = makerRootState(id);
  for (const [k, v] of Object.entries(st.vars)) {
    if (v === null) root.style.removeProperty(k);
    else root.style.setProperty(k, v);
  }
  for (const [k, v] of Object.entries(st.data)) {
    if (v === null) delete root.dataset[k];
    else root.dataset[k] = v;
  }
}

export function useMakerTheme(opts: { remote?: boolean } = {}): { readonly active: MakerId | null } {
  const remote = !!opts.remote;
  let mode = $state<MakerAccentMode>(readMode());
  let kept = $state<KeptMaker>({ kept: null, session: null });

  // The setting, as applyAppearance puts it on <html> (here or from the other window).
  $effect(() => {
    if (remote) return;
    const root = document.documentElement;
    const mo = new MutationObserver(() => (mode = readMode()));
    mo.observe(root, { attributes: true, attributeFilter: ['data-maker-accent'] });
    mode = readMode();
    return () => mo.disconnect();
  });

  // Primitives only: frames come ten a second, these change when the ship does.
  const resolved = $derived(resolveSeen(remote, telemetry.maker, mode, telemetry.frame?.snapshot.ship?.class_name, telemetry.context));
  const seen = $derived(resolved.seen);
  const effMode = $derived(resolved.mode);
  const live = $derived(!!telemetry.frame);
  // A new stream session forgets the kept maker (nextKept), even when the frame never went null.
  const session = $derived(telemetry.session);

  $effect(() => {
    const s = seen;
    const on = live;
    const n = session;
    untrack(() => (kept = nextKept(kept, s, on, n)));
  });

  const active = $derived(activeMaker(effMode, kept.kept));
  $effect(() => {
    setMakerOnRoot(active);
    return () => setMakerOnRoot(null);
  });

  return {
    get active() {
      return active;
    },
  };
}
