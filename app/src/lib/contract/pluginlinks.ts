/**
 * Links for sandboxed plugins and the buttons on their pages: types mirrored from
 * app/src-tauri/src/contract/plugin_links.rs plus the client calls. Re-exported by types.ts.
 *
 * A `starorg-codex://plugin/<id>/<link>?...` link is checked by the backend
 * (src-tauri/src/pluginlink.rs), which then asks through this window. The window answers with a
 * ticket, never with a value. Labels are the package's words: plain text, in quotes.
 */
import { call } from './client';
import type { OpenScreen } from './open';

/** Event name of "a plugin link arrived" (no payload; fetch it with `pluginLinksApi.pending()`). */
export const PLUGIN_LINK_EVENT = 'plugin-link';

export interface PluginLinkValue {
  name: string;
  /** Checked, and still somebody else's text: show it as text only. */
  text: string;
}

export interface PluginLinkAsk {
  t: 'ask';
  ticket: number;
  /** The plugin's row in `plugins_list`. */
  id: string;
  /** What the lists call it: a private plugin's own name when there is one to show. */
  plugin: string;
  /** The user's label of a private plugin's maker: it stands beside the name, which is the maker's text. */
  maker: string | null;
  /** The id inside a private plugin's package. */
  own_id: string | null;
  link: string;
  label: string;
  /** In the order the package declares them. */
  values: PluginLinkValue[];
  /** It only opens the plugin's page: `always` may be answered. */
  opens_page: boolean;
}

/** The plugin is there, and is off or may not run. */
export interface PluginLinkOff {
  t: 'off';
  ticket: number;
  id: string;
  plugin: string;
  maker: string | null;
  own_id: string | null;
}

/** `ask` and `off` stay until they are answered or 10 minutes old; the others are told once. */
export type PluginLinkPending = PluginLinkAsk | PluginLinkOff | { t: 'page'; id: string } | { t: 'ignored' };

export type PluginLinkAnswer = 'cancel' | 'open' | 'always';

export interface PluginLinkAnswered {
  /** Show the page of this plugin. */
  page: string | null;
}

export type PluginLinkParamKind = { t: 'text'; max_length: number } | { t: 'number'; min: number; max: number } | { t: 'bool' } | { t: 'choice'; choices: string[] };

export interface PluginLinkParam {
  name: string;
  required: boolean;
  kind: PluginLinkParamKind;
}

export interface PluginLink {
  name: string;
  label: string;
  opens_page: boolean;
  /** The user allowed it for good; `askAgain` takes that back. */
  always: boolean;
  params: PluginLinkParam[];
}

/** A button on the plugin's page. Exactly one of `address` (host and path) and `screen`. */
export interface PluginOpen {
  name: string;
  label: string;
  address: string | null;
  screen: OpenScreen | null;
}

export interface PluginLinks {
  /** The package they were read from; `open` sends it back, so that a press opens what was shown. */
  file: string;
  links: PluginLink[];
  opens: PluginOpen[];
}

export interface PluginOpened {
  /** Show this screen; null: the browser has the address. */
  screen: OpenScreen | null;
}

export interface PluginLinkCommandMap {
  plugin_link_pending: [Record<string, never>, PluginLinkPending | null];
  plugin_link_answer: [{ req: { ticket: number; answer: PluginLinkAnswer } }, PluginLinkAnswered];
  plugin_links: [{ req: { id: string } }, PluginLinks];
  plugin_link_ask_again: [{ req: { id: string; name: string } }, PluginLinks];
  plugin_open: [{ req: { id: string; name: string; file: string } }, PluginOpened];
}

/** Same order as `PLUGIN_LINK_COMMAND_NAMES` in contract/plugin_links.rs (a Rust test compares them). */
export const PLUGIN_LINK_COMMANDS = ['plugin_link_pending', 'plugin_link_answer', 'plugin_links', 'plugin_link_ask_again', 'plugin_open'] as const satisfies readonly (keyof PluginLinkCommandMap)[];

export const pluginLinksApi = {
  /** Call on mount and on `PLUGIN_LINK_EVENT`. */
  pending: () => call('plugin_link_pending', {} as Record<string, never>),
  answer: (ticket: number, answer: PluginLinkAnswer) => call('plugin_link_answer', { req: { ticket, answer } }),
  /** The links and buttons of an installed plugin; empty for one that may not run now. */
  list: (id: string) => call('plugin_links', { req: { id } }),
  /** Takes back "Always allow this link". */
  askAgain: (id: string, name: string) => call('plugin_link_ask_again', { req: { id, name } }),
  /** The user's press on a button of the plugin's page. `file`: of the list it was shown from. */
  open: (id: string, name: string, file: string) => call('plugin_open', { req: { id, name, file } }),
};
