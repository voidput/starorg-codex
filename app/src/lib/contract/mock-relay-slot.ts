/**
 * The relay as a plugin the user installs, in the in-browser mock: `&relayplugin=<state>` gives the
 * relay's row a package state and answers the five commands of contract/relay_slot.rs with the
 * backend's rules in small. Without it the relay is built in, as in every shipped build. Words are
 * the Rust host's (package_state.rs, plugin_index.rs, review.rs); names, hosts and hashes are made up.
 */
import type * as T from './types';
import type * as R from './relay';

const RELAY = 'tools.starorg.relay';

/** The `?relayplugin=` values. */
export const RELAY_PLUGIN_STATES = [
  'none',
  'note',
  'import',
  'locked',
  'installed',
  'update',
  'blocked',
  'blocked_new',
  'old',
  'damaged',
  'newer',
  'unlisted',
  'yanked',
  'unreadable',
  'offline',
  'left',
  'private',
  'loopback',
] as const;
export type RelayPluginDemo = (typeof RELAY_PLUGIN_STATES)[number];
export const relayPluginDemo = (v: string | null): RelayPluginDemo | null => (RELAY_PLUGIN_STATES as readonly string[]).includes(v ?? '') ? (v as RelayPluginDemo) : null;

const SHA = '5b1c9e0f7a24d3865b1c9e0f7a24d3865b1c9e0f7a24d3865b1c9e0f7a24d386';
const NO_PACKAGE = new Set<RelayPluginDemo>(['none', 'note', 'blocked_new', 'offline', 'damaged', 'newer']);

const STATE: Partial<Record<RelayPluginDemo, [string, string]>> = {
  blocked: ['blocked_by_starorg', 'Stopped by StarOrg: a security problem was found in this version.'],
  blocked_new: ['blocked_by_starorg', 'Stopped by StarOrg: this version is stopped for now.'],
  old: ['list_too_old', 'waiting for the stop list: connect to the internet once'],
  damaged: ['stop_list_unreadable', 'the plugin block list on this PC does not read'],
  newer: ['stop_list_newer', 'a newer version of StarOrg Codex wrote the plugin block list on this PC: update the app'],
  unlisted: ['held_not_listed', 'waiting for the official list: connect to the internet once'],
  unreadable: ['installed_list_unreadable', 'the list of installed plugins does not read'],
};

function installed(demo: RelayPluginDemo): T.PluginInstalled {
  return {
    version: '1.0.0',
    sha256: SHA,
    key_id: '0123456789ABCDEF',
    origin: demo === 'unlisted' ? 'file' : 'index',
    listed: demo !== 'unlisted',
    installed_at: '2026-12-29T12:00:00Z',
    update: demo === 'update' || demo === 'blocked' ? '1.1.0' : null,
    not_offered: false,
    yanked: demo === 'yanked',
    grants: ['shared:frame', 'shared:signals', 'shared:session', 'shared:help', 'user_origin:ws', 'user_origin:auth', 'sign_in', 'secrets:token', 'secrets:door', 'team'],
    log: null,
    memory: null,
    content: { looks: 0, panels: 0, mfds: 0, overlays: 0 },
    data: null,
    saved_bytes: 1536,
  };
}

/** The relay's row with that package. */
export function withRelayPackage(list: T.PluginList, demo: RelayPluginDemo): T.PluginList {
  const l = structuredClone(list);
  const p = l.plugins.find((x) => x.id === RELAY);
  if (p) {
    const [state, text] = STATE[demo] ?? (NO_PACKAGE.has(demo) ? ['not_installed', 'not installed'] : ['ready', '']);
    p.package = { state, text, sent_today: 0, sent_per_day: 0, signed_in: false, sign_in_phase: 'none', installed: NO_PACKAGE.has(demo) || demo === 'unreadable' ? null : installed(demo) };
  }
  l.packages = { from_file: true, list_unreadable: demo === 'unreadable', stop_list_damaged: demo === 'damaged' };
  return l;
}

const LINES: [string, string][] = [
  ['shared', 'Sharing: this plugin gets your live readings, single readings of your ship and suit, your play session and the calls for help you send. Only what you switch on is given to it.'],
  ['team', 'Team: this plugin can show the members of a team, with their names and readings, in StarOrg Codex.'],
  ['user_origin', 'Your own address: this plugin can connect to the address you enter for it, and can send there what it is given. Whoever runs that address can read it.'],
  ['sign_in', 'Sign-in: this plugin can open your browser for a sign-in, when you click for it.'],
  ['secrets', "Sign-in data: StarOrg Codex keeps this plugin's sign-in in your system's password store."],
];

/** What its install and its update ask. */
export function relayReviews(): { review: T.PluginReview; update: T.PluginReview } {
  const review: T.PluginReview = {
    ticket: 1,
    id: RELAY,
    name: 'Telemetry relay',
    version: '1.0.0',
    sha256: SHA,
    key_id: '0123456789ABCDEF',
    origin: 'index',
    standing: 'published',
    standing_text: 'Published version',
    previous: null,
    replaces_unpublished: false,
    lines: LINES.map(([kind, text]) => ({ kind, text, more: false })),
    dropped: [],
    content: [],
    levels: [],
    louder: 'This plugin can read your live readings, single readings of your ship and suit, your play session, the calls for help you send and the team it draws, with the names in it and can send to the address you enter. What it reads can leave this PC.',
  };
  const more = { kind: 'memory', text: 'Memory: up to 32 MiB while it runs.', more: true };
  return { review, update: { ...review, version: '1.1.0', previous: '1.0.0', lines: [...review.lines, more] } };
}

export interface RelaySlotCtx {
  demo: RelayPluginDemo;
  /** The relay's package state now. */
  state(): string;
  /** The address the plugin's settings hold. */
  address(): string;
  /** Take over 2.x's address, room and sign-in; sharing stays off. */
  fill(address: string, room: string): void;
  /** Remove the sign-in and the door. */
  forget(): void;
  clearAddress(): void;
  status(): R.RelayStatus;
  fail(code: T.ErrorCode, message: string): never;
}

const OLD = { relay: 'relay.example.org', room: 'alpha' };

/** The five commands; `ctx` null: the relay is built in, or not there. */
export function relaySlotHandlers(ctx: RelaySlotCtx | null) {
  const had = !!ctx && ['note', 'import', 'locked', 'left'].includes(ctx.demo);
  let note = had;
  let ask = had && ctx?.demo !== 'left';
  let saved = had;
  let left = ctx?.demo === 'left';
  const allowed = new Set<string>();
  const facts = (): R.RelaySlot => {
    if (!ctx) return { slot: false, note: false, import: null, saved_sign_in: false, left_in_keyring: false };
    const state = ctx.state();
    return { slot: true, note: note && state === 'not_installed', import: ask && state === 'ready' && !ctx.address() ? { ...OLD } : null, saved_sign_in: saved || !!ctx.address(), left_in_keyring: left };
  };
  const refuse = (c: RelaySlotCtx | null): c is null => c === null;
  const no = () => {
    throw { code: 'not-implemented', message: 'Sharing with a relay is not available in this version.' };
  };
  const need = (): R.RelayAddressNeed => {
    const origin = ctx?.status().origin ?? '';
    const asks = !!origin && !allowed.has(origin);
    return { origin, private: asks && ctx?.demo === 'private', loopback: asks && ctx?.demo === 'loopback' };
  };
  return {
    relay_slot: (): R.RelaySlot => facts(),
    relay_slot_answer: ({ req }: { req: { answer: R.RelaySlotAnswer } }): R.RelaySlot => {
      if (refuse(ctx)) return no() as never;
      switch (req.answer) {
        case 'note_seen':
          note = false;
          break;
        case 'use_saved':
          if (ctx.demo === 'locked') ctx.fail('invalid', 'The saved relay settings were not taken over: the keyring did not answer; unlock it and try again.');
          ask = false;
          ctx.fill(`https://${OLD.relay}`, OLD.room);
          break;
        case 'start_fresh':
          ask = false;
          break;
        case 'forget_address':
          if (ctx.state() !== 'not_installed') ctx.fail('invalid', 'Remove the plugin first.');
          ctx.clearAddress();
          break;
      }
      return facts();
    },
    relay_forget_saved: (): R.RelaySlot => {
      if (refuse(ctx)) return no() as never;
      ctx.forget();
      saved = left = false;
      return facts();
    },
    relay_check_address: (): R.RelayAddressNeed => need(),
    relay_confirm_address: ({ req }: { req: R.RelayAddressNeed }): R.RelayStatus => {
      if (refuse(ctx)) return no() as never;
      if (req.origin !== ctx.status().origin) ctx.fail('stale', 'The relay address was changed. Look at it again.');
      allowed.add(req.origin);
      return ctx.status();
    },
  };
}

type PackageHandlers = {
  plugin_review_index: (a: { req: { id: string } }) => T.PluginReview;
  plugin_install: (a: { req: T.PluginInstallRequest }) => T.PluginList;
  plugin_uninstall: (a: { req: { id: string; saved: T.PluginSavedAnswer } }) => T.PluginList;
  plugins_remove_all: () => T.PluginList;
  plugins_repair_stop_list: () => T.PluginList;
};

/** What the generic packages mock refuses and these states offer. */
export function relayPluginPackages<H extends PackageHandlers>(demo: RelayPluginDemo, h: H, list: T.PluginList, now: () => T.PluginList, relayOn: (on: boolean) => void): H {
  const reset = () => {
    const k = list.plugins.find((p) => p.id === RELAY)?.package;
    if (k) Object.assign(k, { state: 'not_installed', text: 'not installed', installed: null });
    list.packages = { from_file: true, list_unreadable: false, stop_list_damaged: false };
    return now();
  };
  return {
    ...h,
    plugin_review_index: (a: { req: { id: string } }) => {
      if (demo === 'offline') throw { code: 'network-off', message: 'The official list could not be read. Check the internet connection and try again.' };
      return h.plugin_review_index(a);
    },
    // An install and a removal leave it off; an update ends sharing and leaves its switch.
    plugin_install: (a: { req: T.PluginInstallRequest }) => {
      const had = !!list.plugins.find((p) => p.id === RELAY)?.package?.installed;
      const on = !!list.plugins.find((p) => p.id === RELAY)?.enabled;
      h.plugin_install(a);
      relayOn(had && on);
      return now();
    },
    plugin_uninstall: (a: { req: { id: string; saved: T.PluginSavedAnswer } }) => {
      h.plugin_uninstall(a);
      if (a.req.id === RELAY) relayOn(false);
      return now();
    },
    ...(demo === 'unreadable' ? { plugins_remove_all: reset } : {}),
    ...(demo === 'damaged' ? { plugins_repair_stop_list: reset } : {}),
  };
}
