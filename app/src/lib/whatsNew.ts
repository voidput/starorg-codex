/**
 * "What is new in 2.0", once, on Home after an update from 1.x (WhatsNewCard.svelte). A new
 * install never sees it: a first run marks it seen before setup ends. Closed is kept in this
 * webview's storage, like the other one-time notices. Pure, so node tests read it.
 */
import type { ScreenId } from './nav';
import { RELAY_PLUGIN, pluginAnchor } from './plugins.ts';

export const WHATS_NEW_KEY = 'starorg.whatsNew.2_0';

export interface NewLine {
  /** The link's words: the place it opens. */
  label: string;
  text: string;
  /** A page, or a place in Settings. */
  to: { screen: ScreenId } | { setting: string };
}

/** Five at most, in plain words. */
export const WHATS_NEW: readonly NewLine[] = [
  { label: 'Cockpit in the sidebar', text: 'Live telemetry, sharing and your screens are together there. The arrows open what is under each.', to: { screen: 'telemetry' } },
  { label: 'Plugins', text: 'Live telemetry, the local MCP server and more each have one switch. MCP moved here from Advanced.', to: { setting: 'plugins' } },
  { label: 'Designer', text: 'Start from a ready-made screen or make your own, for a second monitor or a paired phone or tablet.', to: { screen: 'tele-designer' } },
  { label: 'Packs', text: 'Add sounds, looks and panels from a file, and share your own.', to: { setting: 'packs' } },
  { label: 'Telemetry relay', text: 'Share the live data you choose with your team. Nothing is sent until you start it.', to: { setting: pluginAnchor(RELAY_PLUGIN) } },
];

/** What to do at app start: show it, or mark it seen (a first run), or nothing. */
export function whatsNewAtStart(firstRun: boolean | null, seen: boolean): 'show' | 'mark' | 'none' {
  if (seen || firstRun === null) return 'none';
  return firstRun ? 'mark' : 'show';
}
